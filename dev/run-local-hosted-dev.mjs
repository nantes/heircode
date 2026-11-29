#!/usr/bin/env node
// Local isolated development launcher: TLS localhost proxy + --dev-synthetic-hosted server.
// NEVER uses production data, NEVER prints credentials/tokens to stdout, NEVER binds non-loopback.
import { execFileSync, spawn } from "node:child_process";
import fs from "node:fs";
import http from "node:http";
import https from "node:https";
import net from "node:net";
import os from "node:os";
import path from "node:path";
import { fileURLToPath } from "node:url";

const here = path.dirname(fileURLToPath(import.meta.url));
const repoRoot = path.resolve(here, "..");

const dbUrl = process.env.DATABASE_URL;
if (!dbUrl || (!dbUrl.includes("127.0.0.1") && !dbUrl.includes("localhost"))) {
  console.error("Refusing to start: DATABASE_URL must target 127.0.0.1 or localhost.");
  process.exit(1);
}

const clientDist = path.resolve(process.env.MEOW_LOCAL_CLIENT_DIST || path.join(repoRoot, "client", "dist"));
if (!fs.existsSync(path.join(clientDist, "index.html"))) {
  console.error("Missing client/dist/index.html. Build hosted client with VITE_MEOW_HOSTED=1 first.");
  process.exit(1);
}

const serverExe = path.resolve(
  process.env.MEOW_DEV_SERVER_BIN ||
    path.join(repoRoot, "server", "target", "debug", process.platform === "win32" ? "server.exe" : "server"),
);
if (!fs.existsSync(serverExe)) {
  console.error("Missing server binary built with --features dev-hosted-runner at " + serverExe);
  process.exit(1);
}

function findOpenPort() {
  return new Promise((resolve, reject) => {
    const srv = net.createServer();
    srv.listen(0, "127.0.0.1", () => {
      const addr = srv.address();
      srv.close((err) => (err ? reject(err) : resolve(addr.port)));
    });
    srv.on("error", reject);
  });
}

function resolveOpenSsl() {
  const candidates =
    process.platform === "win32"
      ? ["openssl", "C:\\Program Files\\Git\\usr\\bin\\openssl.exe"]
      : ["openssl"];
  for (const bin of candidates) {
    try {
      execFileSync(bin, ["version"], { stdio: "ignore" });
      return bin;
    } catch {}
  }
  throw new Error("OpenSSL executable not found (needed for disposable localhost TLS cert).");
}

const httpsPort = Number(process.env.MEOW_DEV_HTTPS_PORT || (await findOpenPort()));
const httpPort = Number(process.env.MEOW_DEV_HTTP_PORT || (await findOpenPort()));
const origin = `https://localhost:${httpsPort}`;

const tlsDir = fs.mkdtempSync(path.join(os.tmpdir(), "meow-dev-tls-"));
const keyPath = path.join(tlsDir, "key.pem");
const certPath = path.join(tlsDir, "cert.pem");
const openssl = resolveOpenSsl();
execFileSync(
  openssl,
  [
    "req",
    "-x509",
    "-newkey",
    "rsa:2048",
    "-keyout",
    keyPath,
    "-out",
    certPath,
    "-days",
    "1",
    "-nodes",
    "-subj",
    "/CN=localhost",
  ],
  { stdio: "ignore" },
);

const backendEnv = {
  ...process.env,
  MEOW_DEV_SYNTHETIC_HOSTED: "1",
  MEOW_BIND_ADDR: `127.0.0.1:${httpPort}`,
  MEOW_DEV_ORIGIN: origin,
  MEOW_LOCAL_CLIENT_DIST: clientDist,
  MEOW_LAB: "1",
  MEOW_LAB_EQUIPMENT: "1",
};

const child = spawn(serverExe, ["--dev-synthetic-hosted"], {
  env: backendEnv,
  stdio: ["ignore", "pipe", "pipe"],
});

let readySeen = false;
child.stdout.on("data", (chunk) => {
  const text = chunk.toString("utf8");
  for (const line of text.split(/\r?\n/)) {
    if (!line.trim()) continue;
    if (line.includes("DEV_HOSTED_READY")) readySeen = true;
    process.stdout.write(`[server] ${line}\n`);
  }
});
child.stderr.on("data", (chunk) => process.stderr.write(`[server] ${chunk.toString("utf8")}`));

// Reverse HTTP + WebSocket upgrade proxy to backend loopback HTTP server.
const proxy = https.createServer(
  { key: fs.readFileSync(keyPath), cert: fs.readFileSync(certPath) },
  (req, res) => {
    const upReq = http.request(
      {
        hostname: "127.0.0.1",
        port: httpPort,
        path: req.url,
        method: req.method,
        headers: req.headers,
      },
      (upRes) => {
        res.writeHead(upRes.statusCode || 502, upRes.headers);
        upRes.pipe(res);
      },
    );
    upReq.on("error", () => {
      if (!res.headersSent) res.writeHead(502);
      res.end("Upstream unavailable");
    });
    req.pipe(upReq);
  },
);

proxy.on("upgrade", (req, socket, head) => {
  const upstream = net.connect(httpPort, "127.0.0.1", () => {
    let raw = `${req.method} ${req.url} HTTP/${req.httpVersion}\r\n`;
    for (let i = 0; i < req.rawHeaders.length; i += 2) {
      raw += `${req.rawHeaders[i]}: ${req.rawHeaders[i + 1]}\r\n`;
    }
    raw += "\r\n";
    upstream.write(raw);
    if (head.length) upstream.write(head);
    upstream.pipe(socket);
    socket.pipe(upstream);
  });
  upstream.on("error", () => socket.destroy());
  socket.on("error", () => upstream.destroy());
});

for (let i = 0; i < 150; i++) {
  if (readySeen) break;
  if (child.exitCode !== null) {
    console.error("Backend exited prematurely with code " + child.exitCode);
    process.exit(1);
  }
  await new Promise((r) => setTimeout(r, 100));
}
if (!readySeen) {
  console.error("Timed out waiting for DEV_HOSTED_READY");
  child.kill();
  process.exit(1);
}

await new Promise((resolve) => proxy.listen(httpsPort, "127.0.0.1", resolve));
console.log(`DEV_PROXY_READY origin=${origin} http=127.0.0.1:${httpPort}`);

function cleanup() {
  proxy.close();
  if (child.exitCode === null) child.kill();
  fs.rmSync(tlsDir, { recursive: true, force: true });
}
process.on("SIGINT", () => {
  cleanup();
  process.exit(0);
});
process.on("SIGTERM", () => {
  cleanup();
  process.exit(0);
});
child.on("exit", (code) => {
  cleanup();
  process.exit(code ?? 0);
});
