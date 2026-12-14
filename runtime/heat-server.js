// heat.js — Next.js + Node.js Unified Full-Stack Engine for Heat
import http from 'node:http';
import fs from 'node:fs';
import path from 'node:path';
import { pathToFileURL } from 'node:url';

export function loadEnv(rootDir = process.cwd()) {
  const envPath = path.join(rootDir, '.env');
  const env = { MODE: process.env.NODE_ENV || 'development' };
  if (fs.existsSync(envPath)) {
    for (const line of fs.readFileSync(envPath, 'utf8').split(/\r?\n/)) {
      const trimmed = line.trim();
      if (!trimmed || trimmed.startsWith('#')) continue;
      const [k, ...v] = trimmed.split('=');
      if (k && k.startsWith('HEAT_')) {
        env[k.trim()] = v.join('=').trim().replace(/^["']|["']$/g, '');
      }
    }
  }
  return env;
}

export function scanPages(pagesDir = path.join(process.cwd(), 'app/pages')) {
  if (!fs.existsSync(pagesDir)) return [];
  return fs.readdirSync(pagesDir)
    .filter((f) => f.endsWith('.jsx') || f.endsWith('.tsx') || f.endsWith('.js'))
    .map((file) => {
      const name = file.replace(/\.(jsx|tsx|js)$/, '');
      const route = name === 'index' ? '/' : '/' + name.replace(/\[([^\]]+)\]/g, ':$1');
      return { route, file: `/app/pages/${file}` };
    });
}

export async function startHeatServer(port = 4000) {
  const env = loadEnv();
  const pages = scanPages();

  const server = http.createServer(async (req, res) => {
    res.setHeader('Access-Control-Allow-Origin', '*');
    res.setHeader('Access-Control-Allow-Methods', 'GET,POST,PUT,DELETE,OPTIONS');
    res.setHeader('Access-Control-Allow-Headers', 'Content-Type,Authorization,x-heat-key');
    if (req.method === 'OPTIONS') { res.writeHead(204); res.end(); return; }

    const url = new URL(req.url, `http://localhost:${port}`);

    if (url.pathname === '/__heat/manifest') {
      res.writeHead(200, { 'Content-Type': 'application/json' });
      res.end(JSON.stringify({ engine: 'heat.js (Next+Node)', pages, env }));
      return;
    }

    if (url.pathname.startsWith('/api/')) {
      const handlerName = url.pathname.replace('/api/', '').replace(/[^a-zA-Z0-9_-]/g, '');
      const handlerFile = path.join(process.cwd(), 'server', 'api', `${handlerName}.js`);
      if (fs.existsSync(handlerFile)) {
        try {
          const mod = await import(`${pathToFileURL(handlerFile).href}?t=${Date.now()}`);
          if (typeof mod.default === 'function') {
            await mod.default(req, res);
            return;
          }
        } catch (err) {
          res.writeHead(500, { 'Content-Type': 'application/json' });
          res.end(JSON.stringify({ error: err.message }));
          return;
        }
      }
      res.writeHead(200, { 'Content-Type': 'application/json' });
      res.end(JSON.stringify({ ok: true, route: url.pathname, runtime: 'heat.js' }));
      return;
    }

    res.writeHead(200, { 'Content-Type': 'application/json' });
    res.end(JSON.stringify({ status: 'heat.js active', pages }));
  });

  server.listen(port, () => {
    console.log(`⚡ heat.js (Next + Node runtime) listening on http://localhost:${port}`);
  });
}

if (process.argv[1] && process.argv[1].endsWith('heat.js')) {
  startHeatServer(Number(process.env.HEAT_API_PORT) || 4000);
}
