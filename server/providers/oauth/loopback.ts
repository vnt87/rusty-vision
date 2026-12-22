import { createServer } from 'node:http';

export interface Loopback {
  redirectUri: string;
  /** The query of the first callback. Rejects on timeout or close. */
  callback: Promise<URLSearchParams>;
  close(): void;
}

/** Waits on 127.0.0.1 for the browser to come back from a sign-in page. */
export async function listenLoopback(path = '/callback', timeoutMs = 300_000, preferredPort = 0): Promise<Loopback> {
  const { promise: callback, resolve, reject } = Promise.withResolvers<URLSearchParams>();
  // fail-open: whoever awaits `callback` still receives the rejection.
  callback.catch(() => {});
  const server = createServer((request, response) => {
    const url = new URL(request.url ?? '/', 'http://127.0.0.1');
    if (url.pathname !== path) return void response.writeHead(404).end();
    response.writeHead(200, { 'content-type': 'text/plain; charset=utf-8', connection: 'close' })
      .end('You can close this tab and return to the app.\nBạn có thể đóng thẻ này và quay lại ứng dụng.');
    resolve(url.searchParams);
    close();
  });
  const listen = (port: number) => new Promise<void>((ready, failed) => {
    server.once('error', failed).listen(port, '127.0.0.1', ready);
  });
  await listen(preferredPort).catch(error => {
    if (!preferredPort || error.code !== 'EADDRINUSE') throw error;
    server.removeAllListeners('error');
    return listen(0);
  });
  const timer = setTimeout(() => { reject(new Error('Sign-in timed out.')); close(); }, timeoutMs);
  timer.unref();
  function close() {
    clearTimeout(timer);
    reject(new Error('Sign-in was cancelled.'));
    server.close();
  }
  const address = server.address();
  const port = typeof address === 'object' && address ? address.port : 0;
  return { redirectUri: `http://127.0.0.1:${port}${path}`, callback, close };
}
