import { execFileSync, spawn, type ChildProcess } from 'node:child_process';
import { createHash } from 'node:crypto';
import * as fs from 'node:fs';
import * as http from 'node:http';
import * as net from 'node:net';
import * as os from 'node:os';
import * as path from 'node:path';
import { expect, test } from '@playwright/test';

const SERVER_BIN = path.resolve(__dirname, '../../../target/debug/tellywatch');

interface MockFileRecord {
  id: string;
  name: string;
  parentId?: string;
  isFolder: boolean;
  content: Buffer;
}

interface MockUploadSession {
  targetFileId?: string;
  fileName: string;
  parentId?: string;
  buffer: Buffer;
}

interface MockGoogleServerHandle {
  baseUrl: string;
  close: () => Promise<void>;
  state: {
    userBackupUploadCount: number;
    lastUserBackupJson: string;
    resumablePutCount: number;
    lastDbSnapshotBytes: number;
    hasFileNamed: (name: string) => boolean;
  };
}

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

async function waitForHealth(baseUrl: string, timeoutMs = 15_000): Promise<void> {
  const deadline = Date.now() + timeoutMs;
  while (Date.now() < deadline) {
    try {
      const res = await fetch(`${baseUrl}/api/v1/health`);
      if (res.ok) return;
    } catch {
      // Server still starting
    }
    await new Promise((r) => setTimeout(r, 100));
  }
  throw new Error(`tellywatch failed healthcheck at ${baseUrl}`);
}

function readRequestBody(req: http.IncomingMessage): Promise<Buffer> {
  return new Promise((resolve, reject) => {
    const chunks: Buffer[] = [];
    req.on('data', (c) => chunks.push(Buffer.isBuffer(c) ? c : Buffer.from(c)));
    req.on('end', () => resolve(Buffer.concat(chunks)));
    req.on('error', reject);
  });
}

async function startMockGoogleServer(): Promise<MockGoogleServerHandle> {
  const files = new Map<string, MockFileRecord>();
  const sessions = new Map<string, MockUploadSession>();
  let nextId = 1;
  const metrics = {
    userBackupUploadCount: 0,
    lastUserBackupJson: '',
    resumablePutCount: 0,
    lastDbSnapshotBytes: 0,
  };

  const allocId = (prefix: string) => `${prefix}-${nextId++}`;

  const server = http.createServer(async (req, res) => {
    const url = new URL(req.url ?? '/', 'http://127.0.0.1');
    const pathname = url.pathname;
    const method = req.method ?? 'GET';

    // 1. OAuth authorization redirect loop
    if (method === 'GET' && pathname === '/o/oauth2/v2/auth') {
      const redirectUri = url.searchParams.get('redirect_uri') ?? '';
      const state = url.searchParams.get('state') ?? '';
      const target = `${redirectUri}?code=e2e-auth-code&state=${encodeURIComponent(state)}`;
      res.writeHead(302, { Location: target });
      res.end();
      return;
    }

    // 2. OAuth token exchange / refresh
    if (method === 'POST' && pathname === '/token') {
      const bodyStr = (await readRequestBody(req)).toString('utf8');
      const payload = bodyStr.includes('grant_type=authorization_code')
        ? {
            access_token: 'e2e-access-initial',
            refresh_token: 'e2e-refresh-token',
            expires_in: 3600,
            token_type: 'Bearer',
            scope: 'https://www.googleapis.com/auth/drive.file https://www.googleapis.com/auth/userinfo.email',
          }
        : {
            access_token: 'e2e-access-refreshed',
            expires_in: 3600,
            token_type: 'Bearer',
          };
      res.writeHead(200, { 'Content-Type': 'application/json' });
      res.end(JSON.stringify(payload));
      return;
    }

    // 3. Google userinfo
    if (method === 'GET' && pathname === '/oauth2/v2/userinfo') {
      res.writeHead(200, { 'Content-Type': 'application/json' });
      res.end(JSON.stringify({ email: 'test-user@example.com' }));
      return;
    }

    // 4. Drive v3 file list / folder creation
    if (pathname === '/drive/v3/files' && method === 'GET') {
      const q = url.searchParams.get('q') ?? '';
      const list = Array.from(files.values())
        .filter((f) => {
          if (q.includes('application/vnd.google-apps.folder')) {
            return f.isFolder && q.includes(`'${f.name}'`);
          }
          return (
            !f.isFolder &&
            q.includes(`'${f.name}'`) &&
            Boolean(f.parentId && q.includes(`'${f.parentId}' in parents`))
          );
        })
        .map((f) => ({
          id: f.id,
          name: f.name,
          size: String(f.content.length),
          modifiedTime: '2026-11-19T12:00:00Z',
          trashed: false,
        }));
      res.writeHead(200, { 'Content-Type': 'application/json' });
      res.end(JSON.stringify({ files: list }));
      return;
    }

    if (pathname === '/drive/v3/files' && method === 'POST') {
      const meta = JSON.parse((await readRequestBody(req)).toString('utf8'));
      const isFolder = meta.mimeType === 'application/vnd.google-apps.folder';
      const id = allocId(isFolder ? 'folder' : 'file');
      files.set(id, {
        id,
        name: meta.name ?? 'TellyWatch',
        parentId: Array.isArray(meta.parents) ? meta.parents[0] : undefined,
        isFolder,
        content: Buffer.alloc(0),
      });
      res.writeHead(200, { 'Content-Type': 'application/json' });
      res.end(JSON.stringify({ id, name: meta.name ?? 'TellyWatch', trashed: false }));
      return;
    }

    // 5. Drive v3 single file metadata or alt=media download
    if (pathname.startsWith('/drive/v3/files/') && method === 'GET') {
      const id = decodeURIComponent(pathname.slice('/drive/v3/files/'.length));
      const f = files.get(id);
      if (!f) {
        res.writeHead(404);
        res.end('not found');
        return;
      }
      if (url.searchParams.get('alt') === 'media') {
        res.writeHead(200, { 'Content-Type': 'application/octet-stream' });
        res.end(f.content);
        return;
      }
      res.writeHead(200, { 'Content-Type': 'application/json' });
      res.end(
        JSON.stringify({
          id: f.id,
          name: f.name,
          size: String(f.content.length),
          modifiedTime: '2026-11-19T12:00:00Z',
          trashed: false,
        }),
      );
      return;
    }

    // 6. Drive v3 multipart & resumable upload initiation
    if (pathname.startsWith('/upload/drive/v3/files') && (method === 'POST' || method === 'PATCH')) {
      const existingId =
        method === 'PATCH'
          ? decodeURIComponent(pathname.slice('/upload/drive/v3/files/'.length))
          : undefined;
      const uploadType = url.searchParams.get('uploadType') ?? '';
      const rawBody = await readRequestBody(req);

      if (uploadType === 'multipart') {
        const ct = String(req.headers['content-type'] ?? '');
        const boundary = ct.split('boundary=')[1]?.replace(/"/g, '').trim() ?? '';
        const parts = rawBody.toString('utf8').split(`--${boundary}`);
        const metaStr = (parts[1] ?? '').split('\r\n\r\n')[1]?.trim() ?? '{}';
        const dataStr = (parts[2] ?? '').split('\r\n\r\n')[1]?.replace(/\r\n$/, '') ?? '{}';
        const meta = JSON.parse(metaStr);
        const id = existingId ?? allocId('json');
        const prev = files.get(id);
        const name = meta.name ?? prev?.name ?? 'tellywatch-backup.json';
        const parentId = Array.isArray(meta.parents) ? meta.parents[0] : prev?.parentId;
        const content = Buffer.from(dataStr, 'utf8');
        files.set(id, { id, name, parentId, isFolder: false, content });
        if (name === 'tellywatch-backup.json') {
          metrics.userBackupUploadCount += 1;
          metrics.lastUserBackupJson = dataStr;
        }
        res.writeHead(200, { 'Content-Type': 'application/json' });
        res.end(
          JSON.stringify({
            id,
            name,
            size: String(content.length),
            modifiedTime: '2026-11-19T12:00:00Z',
          }),
        );
        return;
      }

      if (uploadType === 'resumable') {
        const meta = JSON.parse(rawBody.toString('utf8') || '{}');
        const totalLength = Number(req.headers['x-upload-content-length'] ?? 0);
        const sessId = allocId('sess');
        sessions.set(sessId, {
          targetFileId: existingId,
          fileName: meta.name ?? 'tellywatch.db.gz',
          parentId: Array.isArray(meta.parents) ? meta.parents[0] : undefined,
          buffer: Buffer.alloc(totalLength),
        });
        res.writeHead(200, { Location: `/upload/session/${sessId}` });
        res.end();
        return;
      }
    }

    // 7. Drive v3 resumable chunk PUT
    if (pathname.startsWith('/upload/session/') && method === 'PUT') {
      metrics.resumablePutCount += 1;
      const sessId = decodeURIComponent(pathname.slice('/upload/session/'.length));
      const sess = sessions.get(sessId);
      if (!sess) {
        res.writeHead(404);
        res.end('session not found');
        return;
      }
      const chunk = await readRequestBody(req);
      const cr = String(req.headers['content-range'] ?? '');
      const match = cr.match(/bytes (\d+)-(\d+)\/(\d+)/);
      if (!match) {
        res.writeHead(400);
        res.end('missing content-range');
        return;
      }
      const start = Number(match[1]);
      const end = Number(match[2]);
      const total = Number(match[3]);
      chunk.copy(sess.buffer, start);

      if (end + 1 < total) {
        res.writeHead(308, { Range: `bytes=0-${end}` });
        res.end();
        return;
      }

      sessions.delete(sessId);
      const id = sess.targetFileId ?? allocId('db');
      const prev = files.get(id);
      files.set(id, {
        id,
        name: sess.fileName,
        parentId: sess.parentId ?? prev?.parentId,
        isFolder: false,
        content: sess.buffer,
      });
      metrics.lastDbSnapshotBytes = sess.buffer.length;
      res.writeHead(200, { 'Content-Type': 'application/json' });
      res.end(
        JSON.stringify({
          id,
          name: sess.fileName,
          size: String(sess.buffer.length),
          modifiedTime: '2026-11-19T12:00:00Z',
        }),
      );
      return;
    }

    res.writeHead(404);
    res.end(`unhandled mock route ${method} ${pathname}`);
  });

  await new Promise<void>((resolve) => server.listen(0, '127.0.0.1', resolve));
  const { port } = server.address() as net.AddressInfo;

  return {
    baseUrl: `http://127.0.0.1:${port}`,
    close: () => new Promise<void>((resolve) => server.close(() => resolve())),
    state: {
      get userBackupUploadCount() {
        return metrics.userBackupUploadCount;
      },
      get lastUserBackupJson() {
        return metrics.lastUserBackupJson;
      },
      get resumablePutCount() {
        return metrics.resumablePutCount;
      },
      get lastDbSnapshotBytes() {
        return metrics.lastDbSnapshotBytes;
      },
      hasFileNamed: (name: string) =>
        Array.from(files.values()).some((f) => !f.isFolder && f.name === name),
    },
  };
}

function executeSql(dbPath: string, sql: string): string {
  return execFileSync('sqlite3', ['-cmd', '.timeout 5000', dbPath], {
    input: sql,
    encoding: 'utf8',
    stdio: ['pipe', 'pipe', 'pipe'],
  });
}

function seedCatalogAndFillerShows(dbPath: string) {
  const fillerRows: string[] = [];
  for (let i = 1; i <= 320; i++) {
    // High-entropy overview blobs ensure gzipped VACUUM INTO snapshot exceeds 64 KiB for multi-chunk PUTs
    const entropy = Array.from({ length: 6 }, (_, block) =>
      createHash('sha256').update(`filler-${i}-${block}`).digest('hex'),
    ).join('');
    fillerRows.push(
      `('filler-${i}', 'Filler Show ${i}', 2020, '${entropy}', '[]', ${i}.0)`,
    );
  }

  executeSql(
    dbPath,
    `
    DELETE FROM tmdb_jobs;
    DELETE FROM user_watch_history;
    DELETE FROM watchlist;
    DELETE FROM show_videos;
    DELETE FROM show_providers;
    DELETE FROM show_details;
    DELETE FROM episodes;
    DELETE FROM seasons;
    DELETE FROM shows;

    INSERT INTO shows (id, title, release_year, overview, provider_ids, popularity)
    VALUES
    ('slow-horses', 'Slow Horses', 2022, 'British espionage drama series.', '["apple_tv_plus"]', 95.0),
    ${fillerRows.join(',\n    ')};

    INSERT INTO show_details (show_id, tagline, backdrop_url, bbfc_rating, genres, episode_run_time, status)
    VALUES
    ('slow-horses', 'Misfit spies saving Britain.', 'https://image.tmdb.org/t/p/w1280/backdrop.jpg', '15', '["Drama", "Thriller"]', 45, 'Returning Series');

    INSERT INTO seasons (show_id, season_number, episode_count, name)
    VALUES
    ('slow-horses', 1, 2, 'Season 1');

    INSERT INTO episodes (show_id, season_number, episode_number, name, air_date)
    VALUES
    ('slow-horses', 1, 1, 'Failure''s Contagious', '2022-04-01'),
    ('slow-horses', 1, 2, 'Work Drinks', '2022-04-01');
  `,
  );
}

function wipeAllShowAndUserTables(dbPath: string) {
  executeSql(
    dbPath,
    `
    DELETE FROM tmdb_jobs;
    DELETE FROM user_watch_history;
    DELETE FROM watchlist;
    DELETE FROM show_videos;
    DELETE FROM show_providers;
    DELETE FROM show_details;
    DELETE FROM episodes;
    DELETE FROM seasons;
    DELETE FROM shows;
  `,
  );
}

async function expectSlowHorsesInWatchlist(page: import('@playwright/test').Page): Promise<void> {
  const card = page.locator('.watchlist-card-wrapper[data-show-id="slow-horses"]');
  const caughtUpToggle = page.locator('.watchlist-caught-up-toggle-btn');
  await expect(card.or(caughtUpToggle).first()).toBeVisible({ timeout: 10_000 });
  if (
    (await caughtUpToggle.count()) > 0 &&
    (await caughtUpToggle.getAttribute('aria-expanded')) === 'false'
  ) {
    await caughtUpToggle.click();
  }
  await expect(card).toBeVisible();
}

test.describe('dual-tier google drive cloud backup & disaster recovery e2e', () => {
  test('connects oauth, debounces tier-1 sync, uploads multi-chunk tier-2 snapshot, wipes db, restores full db + overlay, and restores user-only with priority-100 queue', async ({
    page,
  }) => {
    const tmpRoot = fs.mkdtempSync(path.join(os.tmpdir(), 'tellywatch-cloud-e2e-'));
    const cfgDir = path.join(tmpRoot, '.tellywatch');
    fs.mkdirSync(cfgDir, { recursive: true });
    fs.writeFileSync(path.join(cfgDir, 'tellywatch.toml'), 'tmdb_api_key = "e2e_dummy_key"\n');
    const dbPath = path.join(cfgDir, 'tellywatch-cloud.db');

    const mockGoogle = await startMockGoogleServer();
    const appPort = await freePort();
    const appUrl = `http://127.0.0.1:${appPort}`;

    const server: ChildProcess = spawn(SERVER_BIN, ['--no-browser'], {
      env: {
        ...process.env,
        PORT: String(appPort),
        HOME: tmpRoot,
        TELLYWATCH_DB_PATH: dbPath,
        TELLYWATCH_GOOGLE_MOCK_BASE_URL: mockGoogle.baseUrl,
        TELLYWATCH_GOOGLE_UPLOAD_CHUNK_BYTES: '65536',
        HTTP_PROXY: 'http://127.0.0.1:1',
        HTTPS_PROXY: 'http://127.0.0.1:1',
        NO_PROXY: '127.0.0.1,localhost',
      },
      stdio: ['ignore', 'pipe', 'pipe'],
    });

    try {
      await waitForHealth(appUrl);
      seedCatalogAndFillerShows(dbPath);

      // 1. Open Settings modal -> enter OAuth creds -> Connect Google Drive via mock OAuth loopback
      await page.goto(appUrl);
      await expect(page.locator('.app-shell')).toBeVisible();
      await page.locator('.settings-gear-btn').click();

      const modal = page.locator('.settings-card');
      await expect(modal).toBeVisible();
      await modal.locator('[data-settings-tab="backup"]').click();
      await modal.locator('#gdrive-client-id-input').fill('e2e-oauth-client-id');
      await modal.locator('#gdrive-client-secret-input').fill('e2e-oauth-secret');
      await modal.locator('.cloud-backup-connect-btn').click();

      await page.waitForURL(/.*#\/?settings/);
      const settingsSection = page.locator('.settings-container .cloud-backup-section');
      await expect(settingsSection.locator('.cloud-backup-badge')).toContainText(
        'Connected as test-user@example.com',
        { timeout: 10_000 },
      );

      // 2. Add Slow Horses to watchlist & mark S1E1 watched -> wait for 3s debounced Tier 1 upload
      await page.goto(`${appUrl}/#show/slow-horses`);
      await expect(page.locator('.show-detail-container')).toBeVisible();
      const wlBtn = page.locator('.watchlist-toggle-btn');
      await expect(wlBtn).toBeVisible();
      await wlBtn.click();
      await expect(wlBtn).toContainText('In Watchlist');

      const s1e1Toggle = page.locator('.episode-card[data-episode-number="1"] .episode-watch-toggle');
      await expect(s1e1Toggle).toBeVisible();
      await s1e1Toggle.click();
      await expect(s1e1Toggle).toHaveClass(/watched/);

      await expect
        .poll(() => mockGoogle.state.userBackupUploadCount, { timeout: 12_000 })
        .toBeGreaterThanOrEqual(1);
      const countAfterS1E1 = mockGoogle.state.userBackupUploadCount;
      expect(mockGoogle.state.lastUserBackupJson).toContain('"slow-horses"');

      // 3. Open Settings modal -> trigger "Backup Full DB Now" -> verify multi-chunk resumable PUT (>= 2)
      await page.locator('.settings-gear-btn').click();
      await modal.locator('[data-settings-tab="backup"]').click();
      await expect(modal.locator('.cloud-backup-backup-db-btn')).toBeVisible();
      await modal.locator('.cloud-backup-backup-db-btn').click();
      await expect(modal.locator('.cloud-backup-feedback')).toContainText(
        'Full DB snapshot backed up',
        { timeout: 15_000 },
      );
      expect(mockGoogle.state.resumablePutCount).toBeGreaterThanOrEqual(2);
      expect(mockGoogle.state.lastDbSnapshotBytes).toBeGreaterThan(65536);
      await expect(modal.locator('.cloud-backup-db-meta')).not.toContainText('Never backed up');
      await page.locator('.settings-close-btn').click();

      // 4. Mark S1E2 watched AFTER the T0 DB snapshot -> wait for Tier 1 debounced upload ahead of T0
      const s1e2Toggle = page.locator('.episode-card[data-episode-number="2"] .episode-watch-toggle');
      await expect(s1e2Toggle).toBeVisible();
      await s1e2Toggle.click();
      await expect(s1e2Toggle).toHaveClass(/watched/);

      await expect
        .poll(() => mockGoogle.state.userBackupUploadCount, { timeout: 12_000 })
        .toBeGreaterThan(countAfterS1E1);
      expect(mockGoogle.state.lastUserBackupJson).toContain('"episode_number":2');

      // 5. Wipe local database completely
      wipeAllShowAndUserTables(dbPath);
      const wlEmptyCheck = await (await fetch(`${appUrl}/api/v1/watchlist`)).json();
      expect(wlEmptyCheck).toEqual([]);

      // 6. Restore Full DB from Google Drive -> confirms dialog -> restores hydrated catalog + T1 S1E2 overlay without server restart
      await page.locator('.settings-gear-btn').click();
      await modal.locator('[data-settings-tab="backup"]').click();
      await modal.locator('.cloud-backup-restore-db-btn').click();
      await expect(modal.locator('.cloud-backup-confirm-banner')).toContainText('tellywatch.db.gz');
      await modal.locator('.cloud-backup-confirm-btn').click();
      await expect(modal.locator('.cloud-backup-feedback')).toContainText(
        'Full database restored',
        { timeout: 20_000 },
      );
      await page.locator('.settings-close-btn').click();

      await page.goto(`${appUrl}/#watchlist`);
      await expectSlowHorsesInWatchlist(page);

      await page.goto(`${appUrl}/#show/slow-horses`);
      await expect(page.locator('.hero-tagline')).toContainText('Misfit spies saving Britain.');
      await expect(
        page.locator('.episode-card[data-episode-number="1"] .episode-watch-toggle'),
      ).toHaveClass(/watched/);
      await expect(
        page.locator('.episode-card[data-episode-number="2"] .episode-watch-toggle'),
      ).toHaveClass(/watched/);

      // 7. Wipe local database again -> verify "Restore User Data..." creates stubs and queues Priority 100 in tmdb_jobs
      wipeAllShowAndUserTables(dbPath);
      await page.locator('.settings-gear-btn').click();
      await modal.locator('[data-settings-tab="backup"]').click();
      await modal.locator('.cloud-backup-restore-user-btn').click();
      await expect(modal.locator('.cloud-backup-confirm-banner')).toContainText(
        'tellywatch-backup.json',
      );
      await modal.locator('.cloud-backup-confirm-btn').click();
      await expect(modal.locator('.cloud-backup-feedback')).toContainText(
        'queued for hydration',
        { timeout: 15_000 },
      );

      const jobPrio = executeSql(
        dbPath,
        "SELECT priority FROM tmdb_jobs WHERE job_type = 'show' AND show_id = 'slow-horses' AND season_number = -1;",
      ).trim();
      expect(jobPrio).toBe('100');

      // 8. Disconnect preserves local DB and remote Drive backup files
      await modal.locator('.cloud-backup-disconnect-btn').click();
      await expect(modal.locator('.cloud-backup-badge')).toContainText('Disconnected');
      await page.locator('.settings-close-btn').click();

      await page.goto(`${appUrl}/#watchlist`);
      await expectSlowHorsesInWatchlist(page);
      expect(mockGoogle.state.hasFileNamed('tellywatch-backup.json')).toBe(true);
      expect(mockGoogle.state.hasFileNamed('tellywatch.db.gz')).toBe(true);
    } finally {
      server.kill('SIGTERM');
      await new Promise((resolve) => server.once('exit', resolve));
      await mockGoogle.close();
      fs.rmSync(tmpRoot, { recursive: true, force: true });
    }
  });
});
