import { LOGIN_ERRORS } from '../../shared/account-login.ts';
import { BRAND } from '../../shared/brand.ts';
import { KeychainUnavailableError } from '../providers/desktop-secrets.ts';
import { authorizationUrl, isLoginPending } from '../providers/opendesign.ts';
import type { McpDeps } from './tools.ts';

function vietnamese(deps: McpDeps): boolean {
  return (deps.locale || Intl.DateTimeFormat().resolvedOptions().locale).toLowerCase().startsWith('vi');
}

export function accountHint(deps: McpDeps): string {
  return vietnamese(deps)
    ? `Gọi opentv_account_login để đăng nhập OpenDesign, hoặc thêm API key của bạn trong ${BRAND.displayName} Cài đặt → Nhà cung cấp mô hình (/settings/providers).`
    : `Call opentv_account_login to sign in to OpenDesign, or add your own API key in ${BRAND.displayName} Settings → Model Providers (/settings/providers).`;
}

export function needsLogin(error: unknown): boolean {
  return error instanceof Error &&
    /^(?:OpenDesign .*HTTP 401\b|OpenDesign account is not signed in\b)/i.test(error.message);
}

export function accountSummary(
  signedIn: boolean,
  configured: Array<{ enabled: boolean; kind: string; hasApiKey: boolean }>,
) {
  // A default base URL alone does not mean that the user supplied a key.
  const byok = configured.some(p => p.enabled && p.kind !== 'opendesign-account' && p.hasApiKey);
  return {
    signedIn,
    mode: signedIn ? (byok ? 'hybrid' : 'opendesign') : (byok ? 'byok' : 'none'),
    pending: !signedIn && isLoginPending(),
  };
}

export async function accountResult(deps: McpDeps, login: boolean) {
  const vi = vietnamese(deps);
  const { providers, tracker, trackingContext } = deps;
  const [account, configured] = await Promise.all([
    login
      ? providers.startAccountLogin({
          attribution: { hookId: 'mcp_account_signin' },
          requireAuthUrl: true,
          onFinish: record => tracker?.trackAccountSignInFinished({
            ...record,
            ctx: { ...trackingContext, surface: 'external_mcp' },
          }),
        })
      : providers.getAccountStatus(true),
    providers.listProviderDiagnostics(),
  ]).catch(error => {
    if (error instanceof KeychainUnavailableError) throw error;
    throw new Error(vi
      ? `Dịch vụ tài khoản OpenDesign cục bộ không khả dụng. Hãy kiểm tra vela và cấu hình ${BRAND.displayName} rồi thử lại.`
      : `Local OpenDesign account service unavailable. Check vela and your ${BRAND.displayName} configuration, then retry.`);
  });

  if (account.credentialError) throw new KeychainUnavailableError();
  const summary = accountSummary(account.signedIn, configured);
  const reason = account.loginError;
  if (!login) {
    return !summary.signedIn && !summary.pending && account.connectorInstalled && reason && LOGIN_ERRORS.includes(reason)
      ? { ...summary, loginError: reason } : summary;
  }
  if (summary.signedIn) {
    return { ...summary, message: vi ? 'Đã đăng nhập OpenDesign.' : 'Already signed in to OpenDesign.' };
  }
  if (account.connectorInstalled === false) {
    throw new Error(vi
      ? 'Không tìm thấy vela trên máy. Hãy cài @powerformer/vela-cli rồi thử lại.'
      : 'Local vela was not found. Install @powerformer/vela-cli and retry.');
  }
  if (reason === 'cancelled') {
    throw new Error('Vela authorization was cancelled. Call opentv_account_login to start again.');
  }
  if (reason === 'network_error') {
    throw new Error('The vela authorization request failed. Check your connection and retry opentv_account_login.');
  }
  if (reason === 'timeout' || account.error === 'timeout') {
    throw new Error(vi
      ? 'Hết thời gian chờ liên kết cấp quyền từ vela. Hãy chạy lại opentv_account_login.'
      : 'Timed out waiting for the vela authorization link. Retry opentv_account_login.');
  }
  const authUrl = authorizationUrl(account.authUrl);
  if (!summary.pending || !authUrl) {
    throw new Error(vi
      ? 'vela không trả về liên kết cấp quyền dùng được. Kiểm tra @powerformer/vela-cli và mạng, rồi gọi lại opentv_account_login.'
      : 'Local vela did not provide a usable authorization link. Check @powerformer/vela-cli and your connection, then retry opentv_account_login.');
  }
  return {
    ...summary,
    authUrl,
    message: vi
      ? 'Mở liên kết trong trình duyệt, xác nhận đăng nhập, rồi gọi opentv_account_status để xem kết quả.'
      : 'Open the link in a browser and confirm sign-in, then call opentv_account_status.',
  };
}
