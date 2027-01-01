import { isDomain } from "./company.js";

const FOUND_S = 7 * 24 * 60 * 60;
const MISSING_S = 24 * 60 * 60;
const MAX_BYTES = 256 * 1024;
const TIMEOUT_MS = 4000;
const AGENT = "leaf-site-favicon/1 (+https://leaf.dipxsy.app)";

const TYPES = {
  "image/png": "image/png",
  "image/jpeg": "image/jpeg",
  "image/gif": "image/gif",
  "image/webp": "image/webp",
  "image/svg+xml": "image/svg+xml",
  "image/x-icon": "image/x-icon",
  "image/vnd.microsoft.icon": "image/x-icon",
};
const BY_EXT = { png: "image/png", jpg: "image/jpeg", jpeg: "image/jpeg", gif: "image/gif", webp: "image/webp", svg: "image/svg+xml", ico: "image/x-icon" };

const typeOf = (res, url) => {
  const said = (res.headers.get("content-type") ?? "").split(";")[0].trim().toLowerCase();
  if (TYPES[said]) return TYPES[said];
  if (said.startsWith("text/html")) return null;
  const ext = new URL(url).pathname.split(".").pop()?.toLowerCase() ?? "";
  return BY_EXT[ext] ?? null;
};

const readCapped = async (res) => {
  if (Number(res.headers.get("content-length") ?? 0) > MAX_BYTES) return null;
  const reader = res.body?.getReader();
  if (!reader) return null;
  const chunks = [];
  let size = 0;
  for (;;) {
    const { done, value } = await reader.read();
    if (done) break;
    size += value.byteLength;
    if (size > MAX_BYTES) {
      await reader.cancel();
      return null;
    }
    chunks.push(value);
  }
  const out = new Uint8Array(size);
  let at = 0;
  for (const c of chunks) {
    out.set(c, at);
    at += c.byteLength;
  }
  return out;
};

const get = (url) =>
  fetch(url, { headers: { "user-agent": AGENT }, redirect: "follow", signal: AbortSignal.timeout(TIMEOUT_MS) });

const iconLinks = async (domain) => {
  const found = [];
  let page;
  try {
    page = await get(`https://${domain}/`);
  } catch {
    return found;
  }
  if (!page.ok || !(page.headers.get("content-type") ?? "").includes("text/html")) return found;
  const base = page.url || `https://${domain}/`;
  await new HTMLRewriter()
    .on("link[rel][href]", {
      element(el) {
        const rel = (el.getAttribute("rel") ?? "").toLowerCase().split(/\s+/);
        if (!rel.includes("icon") && !rel.includes("apple-touch-icon")) return;
        let href;
        try {
          href = new URL(el.getAttribute("href") ?? "", base);
        } catch {
          return;
        }
        if (href.protocol !== "https:" && href.protocol !== "http:") return;
        const sizes = (el.getAttribute("sizes") ?? "").match(/\d+/g)?.map(Number) ?? [];
        const svg = (el.getAttribute("type") ?? "").includes("svg") || href.pathname.endsWith(".svg");
        const size = svg ? 1024 : Math.max(sizes[0] ?? 0, rel.includes("apple-touch-icon") ? 180 : 32);
        found.push({ url: href.href, size });
      },
    })
    .transform(page)
    .arrayBuffer();
  return found.sort((a, b) => b.size - a.size);
};

const find = async (domain) => {
  const tried = new Set();
  for (const { url } of [...(await iconLinks(domain)), { url: `https://${domain}/favicon.ico` }]) {
    if (tried.has(url)) continue;
    tried.add(url);
    let res;
    try {
      res = await get(url);
    } catch {
      continue;
    }
    const type = res.ok ? typeOf(res, res.url || url) : null;
    if (!type) continue;
    const body = await readCapped(res).catch(() => null);
    if (body?.byteLength) return { type, body };
  }
  return null;
};

export const favicon = async (request, ctx) => {
  if (request.method !== "GET") return new Response("Use GET.\n", { status: 405 });
  const domain = (new URL(request.url).searchParams.get("domain") ?? "").toLowerCase();
  if (!isDomain(domain)) return new Response("Pass ?domain= as a hostname such as acme.com.\n", { status: 400 });

  const key = new Request(new URL(`/api/favicon?domain=${domain}`, request.url));
  const cache = caches.default;
  const hit = await cache.match(key);
  if (hit) return hit;

  const icon = await find(domain).catch((err) => {
    console.warn("favicon: lookup failed", domain, err);
    return null;
  });
  const res = icon
    ? new Response(icon.body, {
        headers: {
          "content-type": icon.type,
          "cache-control": `public, max-age=${FOUND_S}`,
          "content-security-policy": "default-src 'none'; style-src 'unsafe-inline'; sandbox",
          "x-content-type-options": "nosniff",
        },
      })
    : new Response("No icon found.\n", { status: 404, headers: { "cache-control": `public, max-age=${MISSING_S}` } });
  ctx.waitUntil(cache.put(key, res.clone()));
  return res;
};
