import { BRAND } from './brand.ts';
import type { ProviderConnectionErrorCode, ProviderKind, ProviderTestResult } from './types.ts';
import { localH3WeightMessage } from './media-limit.ts';

const TLS_ERROR_CODES = new Set([
  'DEPTH_ZERO_SELF_SIGNED_CERT',
  'SELF_SIGNED_CERT_IN_CHAIN',
  'CERT_HAS_EXPIRED',
  'CERT_NOT_YET_VALID',
  'UNABLE_TO_VERIFY_LEAF_SIGNATURE',
  'UNABLE_TO_GET_ISSUER_CERT',
  'UNABLE_TO_GET_ISSUER_CERT_LOCALLY',
  'ERR_TLS_CERT_ALTNAME_INVALID',
]);

const TIMEOUT_ERROR_CODES = new Set([
  'ETIMEDOUT',
  'UND_ERR_CONNECT_TIMEOUT',
  'UND_ERR_HEADERS_TIMEOUT',
  'UND_ERR_BODY_TIMEOUT',
]);

const CONNECTION_REFUSED_CODES = new Set([
  'ECONNREFUSED',
  'ECONNRESET',
  'EPIPE',
  'UND_ERR_SOCKET',
]);

const DNS_ERROR_CODES = new Set([
  'ENOTFOUND',
  'EAI_AGAIN',
  'EAI_NONAME',
  'EAI_FAIL',
]);

const NETWORK_UNREACHABLE_CODES = new Set([
  'EHOSTUNREACH',
  'ENETUNREACH',
  'ENETDOWN',
  'EHOSTDOWN',
  'UND_ERR_CONNECT',
]);

export function extractSafeEndpointTarget(baseUrl?: string): string | undefined {
  const trimmed = baseUrl?.trim();
  if (!trimmed || /^h3c:\/\//i.test(trimmed)) return undefined;
  try {
    const parsed = new URL(trimmed);
    if (parsed.protocol !== 'http:' && parsed.protocol !== 'https:') return undefined;
    return parsed.host || undefined;
  } catch {
    return undefined;
  }
}

export function isLocalProviderEndpoint(kind?: ProviderKind, baseUrl?: string): boolean {
  if (kind === 'local-video') return true;
  const trimmed = baseUrl?.trim();
  if (!trimmed) return false;
  try {
    const parsed = new URL(trimmed);
    const host = parsed.hostname.toLowerCase().replace(/^\[|\]$/g, '');
    return (
      host === 'localhost' ||
      host === '127.0.0.1' ||
      host === '0.0.0.0' ||
      host === '::1' ||
      host.startsWith('127.') ||
      host.endsWith('.local') ||
      host.endsWith('.localhost')
    );
  } catch {
    return false;
  }
}

export function sanitizeProviderErrorMessage(raw: string, secretToStrip?: string): string {
  let out = raw;
  const secret = secretToStrip?.trim();
  if (secret) {
    out = out.split(secret).join('[redacted]');
  }
  out = out
    .replace(/(?:Bearer|Key)\s+\S+/gi, '[redacted]')
    .replace(/\b(?:https?|h3c):\/\/\S+/gi, (match) => extractSafeEndpointTarget(match) ?? '[url]')
    .replace(/[^\s/@:]+:[^\s/@]+@[^\s/]+/g, '[redacted]')
    .replace(/(?:\/Users\/|\/home\/|\/private\/|\/tmp\/|\/var\/|[A-Za-z]:\\)[^\s'")]+/g, '[path]');
  return out.trim();
}

function collectErrorSignals(error: unknown): {
  codes: Set<string>;
  names: Set<string>;
  messages: string[];
} {
  const codes = new Set<string>();
  const names = new Set<string>();
  const messages: string[] = [];
  const visited = new Set<unknown>();

  const walk = (node: unknown, depth: number): void => {
    if (node == null || depth > 8 || visited.has(node)) return;
    if (typeof node === 'string') {
      const trimmed = node.trim();
      if (trimmed) messages.push(trimmed);
      return;
    }
    if (typeof node !== 'object') return;
    visited.add(node);

    const rec = node as {
      code?: unknown;
      errno?: unknown;
      name?: unknown;
      message?: unknown;
      cause?: unknown;
      errors?: unknown;
    };
    if (typeof rec.code === 'string' && rec.code.trim()) codes.add(rec.code.trim());
    if (typeof rec.errno === 'string' && rec.errno.trim()) codes.add(rec.errno.trim());
    if (typeof rec.name === 'string' && rec.name.trim()) names.add(rec.name.trim());
    if (typeof rec.message === 'string' && rec.message.trim()) messages.push(rec.message.trim());

    if (rec.cause !== undefined) walk(rec.cause, depth + 1);
    if (Array.isArray(rec.errors)) {
      for (const child of rec.errors) walk(child, depth + 1);
    }
  };

  walk(error, 0);
  return { codes, names, messages };
}

export function classifyProviderConnectionError(error: unknown): ProviderConnectionErrorCode | null {
  const { codes, names, messages } = collectErrorSignals(error);
  const joined = messages.join(' | ');

  if (
    codes.has('ERR_INVALID_URL') ||
    /\binvalid url\b|\bfailed to parse url\b|\bincludes credentials\b|\bunknown scheme\b|\bcannot be constructed from a url\b/i.test(
      joined,
    )
  ) {
    return 'invalid_url';
  }

  for (const code of codes) {
    if (TIMEOUT_ERROR_CODES.has(code)) return 'timeout';
  }
  if (
    names.has('TimeoutError') ||
    names.has('AbortError') ||
    /\btimed?\s*out\b|\btimeout\b|\bETIMEDOUT\b|\bUND_ERR_(?:CONNECT|HEADERS|BODY)_TIMEOUT\b|\boperation was aborted\b/i.test(
      joined,
    )
  ) {
    return 'timeout';
  }

  for (const code of codes) {
    if (CONNECTION_REFUSED_CODES.has(code)) return 'connection_refused';
  }
  if (/\bECONNREFUSED\b|\bconnection refused\b|\bECONNRESET\b/i.test(joined)) {
    return 'connection_refused';
  }

  for (const code of codes) {
    if (DNS_ERROR_CODES.has(code)) return 'dns_not_found';
  }
  if (/\bENOTFOUND\b|\bEAI_AGAIN\b|\bEAI_NONAME\b|\bgetaddrinfo\b|\bcould not resolve host\b/i.test(joined)) {
    return 'dns_not_found';
  }

  for (const code of codes) {
    if (TLS_ERROR_CODES.has(code) || code.startsWith('ERR_TLS_')) return 'tls_error';
  }
  if (
    /\b(?:self[- ]signed|unable to verify|cert(?:ificate)?\s+(?:has expired|not yet valid|invalid)|tls\s+handshake|ssl\s+error|ERR_TLS_)\b/i.test(
      joined,
    )
  ) {
    return 'tls_error';
  }

  for (const code of codes) {
    if (NETWORK_UNREACHABLE_CODES.has(code)) return 'network_unreachable';
  }
  if (
    /\bfetch failed\b|\bfailed to fetch\b|\bnetworkerror when attempting to fetch resource\b|\bload failed\b|\bEHOSTUNREACH\b|\bENETUNREACH\b/i.test(
      joined,
    )
  ) {
    return 'network_unreachable';
  }

  return null;
}

export interface FormatProviderConnectionErrorOptions {
  code: ProviderConnectionErrorCode;
  locale: 'vi-VN' | 'en';
  providerKind?: ProviderKind;
  target?: string;
  isLocal?: boolean;
}

export function formatProviderConnectionError(opts: FormatProviderConnectionErrorOptions): string {
  const { code, locale, providerKind, target } = opts;
  const isLocalVideo = providerKind === 'local-video';
  const local = Boolean(opts.isLocal || isLocalVideo);

  if (locale === 'vi-VN') {
    const suffix = target ? ` (${target})` : '';
    switch (code) {
      case 'connection_refused':
      case 'network_unreachable':
        if (isLocalVideo) {
          return `Không kết nối được dịch vụ trên máy${suffix}. Hãy hoàn tất khởi động một chạm hoặc kiểm tra địa chỉ dịch vụ.`;
        }
        if (local) {
          return `Không kết nối được dịch vụ trên máy${suffix}. Hãy xác nhận dịch vụ đã chạy hoặc kiểm tra địa chỉ.`;
        }
        return `Không kết nối được dịch vụ của nhà cung cấp${suffix}. Hãy kiểm tra địa chỉ dịch vụ và mạng.`;
      case 'dns_not_found':
        return `Không phân giải được tên miền${suffix}. Hãy kiểm tra URL gốc và kết nối mạng.`;
      case 'timeout':
        if (isLocalVideo) {
          return `Hết thời gian kết nối dịch vụ trên máy${suffix}. Hãy xác nhận dịch vụ đang chạy bình thường, hoặc thử lại sau.`;
        }
        if (local) {
          return `Hết thời gian kết nối dịch vụ trên máy${suffix}. Hãy xác nhận dịch vụ chạy bình thường hoặc kiểm tra địa chỉ.`;
        }
        return `Hết thời gian kết nối nhà cung cấp${suffix}. Hãy kiểm tra mạng, proxy hoặc thử lại sau.`;
      case 'tls_error':
        return `Không thiết lập được kết nối bảo mật (TLS/chứng chỉ)${suffix}. Hãy kiểm tra địa chỉ dịch vụ và chứng chỉ.`;
      case 'invalid_url':
        return 'URL gốc không hợp lệ. Hãy nhập địa chỉ http:// hoặc https:// đầy đủ, không kèm thông tin đăng nhập.';
    }
  }

  const suffix = target ? ` (${target})` : '';
  switch (code) {
    case 'connection_refused':
    case 'network_unreachable':
      if (isLocalVideo) {
        return `Cannot connect to local service${suffix}. Launch the local service first or check the Base URL.`;
      }
      if (local) {
        return `Cannot connect to local service${suffix}. Make sure the local service is running and check the Base URL.`;
      }
      return `Cannot reach provider endpoint${suffix}. Check the Base URL and network connectivity.`;
    case 'dns_not_found':
      return `Could not resolve host${suffix}. Check the Base URL and your network connection.`;
    case 'timeout':
      if (local) {
        return `Connection to local service timed out${suffix}. Verify the local service is running and try again.`;
      }
      return `Connection to provider timed out${suffix}. Check your network or proxy settings and try again.`;
    case 'tls_error':
      return `TLS/SSL handshake failed${suffix}. Check the Base URL and certificate configuration.`;
    case 'invalid_url':
      return 'Invalid Base URL format. Enter a full http:// or https:// URL without embedded credentials.';
  }
}

export function buildProviderConnectionFailure(
  error: unknown,
  opts: {
    providerKind?: ProviderKind;
    baseUrl?: string;
    apiKey?: string;
    latencyMs?: number;
  },
): ProviderTestResult {
  const code = classifyProviderConnectionError(error);
  const target = extractSafeEndpointTarget(opts.baseUrl);
  const isLocal = isLocalProviderEndpoint(opts.providerKind, opts.baseUrl);

  if (code) {
    const vi = formatProviderConnectionError({
      code,
      locale: 'vi-VN',
      providerKind: opts.providerKind,
      target,
      isLocal,
    });
    const en = formatProviderConnectionError({
      code,
      locale: 'en',
      providerKind: opts.providerKind,
      target,
      isLocal,
    });
    return {
      ok: false,
      message: `${vi} ${en}`,
      errorCode: code,
      ...(target ? { errorTarget: target } : {}),
      isLocalEndpoint: isLocal,
      ...(opts.latencyMs !== undefined ? { latencyMs: opts.latencyMs } : {}),
    };
  }

  const raw = error instanceof Error ? error.message : String(error);
  if (/invalid header value|headers\.append/i.test(raw)) {
    return {
      ok: false,
      message: 'Invalid API key.',
      ...(opts.latencyMs !== undefined ? { latencyMs: opts.latencyMs } : {}),
    };
  }
  const cleaned = sanitizeProviderErrorMessage(raw, opts.apiKey) || 'Connection failed.';
  return {
    ok: false,
    message: cleaned,
    ...(opts.latencyMs !== undefined ? { latencyMs: opts.latencyMs } : {}),
  };
}

export function formatProviderTestFailureMessage(
  result: Pick<ProviderTestResult, 'message' | 'errorCode' | 'errorTarget' | 'isLocalEndpoint'>,
  opts: {
    providerKind?: ProviderKind;
    baseUrl?: string;
    isVi: boolean;
  },
): string {
  const locale = opts.isVi ? 'vi-VN' : 'en';
  const target = result.errorTarget ?? extractSafeEndpointTarget(opts.baseUrl);
  const isLocal = result.isLocalEndpoint ?? isLocalProviderEndpoint(opts.providerKind, opts.baseUrl);

  if (result.errorCode) {
    return formatProviderConnectionError({
      code: result.errorCode,
      locale,
      providerKind: opts.providerKind,
      target,
      isLocal,
    });
  }

  const inferred = classifyProviderConnectionError(result.message);
  if (inferred) {
    return formatProviderConnectionError({
      code: inferred,
      locale,
      providerKind: opts.providerKind,
      target,
      isLocal,
    });
  }

  const raw = result.message?.trim() ?? '';
  const h3Weights = localH3WeightMessage(raw, opts.isVi);
  if (h3Weights) return h3Weights;
  if (opts.isVi) {
    if (raw === 'Invalid API key.') {
      return 'Khóa API không đúng định dạng. Hãy kiểm tra xem có xuống dòng hoặc ký tự lạ không.';
    }
    if (raw === 'Failed to fetch the model catalog.' || raw === 'Catalog request failed or returned 0 models.') {
      return 'Không lấy được danh mục mô hình. Hãy kiểm tra khóa API, địa chỉ dịch vụ và mạng.';
    }
  }
  return raw || (opts.isVi ? 'Kết nối thất bại, hãy kiểm tra cấu hình và mạng.' : 'Connection failed.');
}

export function formatLocalApiError(error: unknown, isVi: boolean, fallback: string): string {
  const inferred = classifyProviderConnectionError(error);
  if (inferred) {
    return isVi
      ? `Không kết nối được dịch vụ ${BRAND.displayName} trên máy. Hãy xác nhận dịch vụ đang chạy rồi thử lại.`
      : `Cannot reach the local ${BRAND.displayName} server. Make sure it is running and try again.`;
  }
  const msg = error instanceof Error ? sanitizeProviderErrorMessage(error.message) : '';
  return msg || fallback;
}
