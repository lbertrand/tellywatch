import { spawn, type ChildProcess } from 'node:child_process';
import * as net from 'node:net';
import * as os from 'node:os';
import * as path from 'node:path';
import { test, expect } from '@playwright/test';

const SERVER_BIN = path.resolve(__dirname, '../../target/debug/tellywatch');

function freePort(): Promise<number> {
  return new Promise((resolve, reject) => {
    const probe = net.createServer();
    probe.once('error', reject);
    probe.listen(0, '127.0.0.1', () => {
      const { port } = probe.address() as net.AddressInfo;
      probe.close(() => resolve(port));
    });
  });
}

function isPortBound(port: number): Promise<boolean> {
  return new Promise((resolve) => {
    const socket = net.connect(port, '127.0.0.1');
    socket.once('connect', () => { socket.destroy(); resolve(true); });
    socket.once('error', () => resolve(false));
  });
}

function startServer(port: number): ChildProcess {
  return spawn(SERVER_BIN, ['--no-browser'], {
    env: {
      ...process.env,
      PORT: String(port),
      TELLYWATCH_DB_PATH: path.join(os.tmpdir(), `tellywatch-lifecycle-${port}.db`),
    },
    stdio: ['ignore', 'pipe', 'pipe'],
  });
}

function exited(child: ChildProcess): Promise<number | null> {
  return new Promise((resolve) => child.once('exit', (code) => resolve(code)));
}

async function waitUntil(predicate: () => Promise<boolean>, timeoutMs = 15_000): Promise<void> {
  const deadline = Date.now() + timeoutMs;
  while (Date.now() < deadline) {
    if (await predicate()) return;
    await new Promise((r) => setTimeout(r, 100));
  }
  throw new Error('condition not met within timeout');
}

test.describe('server lifecycle', () => {
  test('port is released and process gone after SIGTERM', async () => {
    const port = await freePort();
    const server = startServer(port);
    const done = exited(server);
    await waitUntil(() => isPortBound(port));

    server.kill('SIGTERM');
    await done;

    expect(await isPortBound(port)).toBe(false);
    expect(server.exitCode !== null || server.signalCode !== null).toBe(true);
  });

  test('server logs stderr and exits non-zero when port is already bound', async () => {
    const blocker = net.createServer();
    await new Promise<void>((resolve) => blocker.listen(0, '127.0.0.1', resolve));
    const { port } = blocker.address() as net.AddressInfo;

    const server = startServer(port);
    let output = '';
    server.stdout?.on('data', (chunk) => (output += chunk));
    server.stderr?.on('data', (chunk) => (output += chunk));
    const code = await exited(server);
    await new Promise((r) => blocker.close(r));

    expect(code).toBe(1);
    expect(output).toContain('Failed to bind');
  });

  test('server exits cleanly within 2 seconds when launched with dead parent pid', async () => {
    const port = await freePort();
    const server = spawn(SERVER_BIN, ['--no-browser', '--parent-pid', '4000000'], {
      env: {
        ...process.env,
        PORT: String(port),
        TELLYWATCH_DB_PATH: path.join(os.tmpdir(), `tellywatch-lifecycle-${port}.db`),
      },
      stdio: ['ignore', 'pipe', 'pipe'],
    });

    const start = Date.now();
    const code = await exited(server);
    const elapsed = Date.now() - start;

    expect(code).toBe(0);
    expect(elapsed).toBeLessThan(2500);
  });
});
