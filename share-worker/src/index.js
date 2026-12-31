// bodySOR 12-character outfit share code Worker (Cloudflare Workers + KV + Rate Limit)
// API:
//   POST /v1/share        -> validates <= 1 KB JSON outfit, rate-limits per IP (10/min burst + 10/hr KV), stores with 180-day TTL, returns 12-char code
//   GET  /v1/share/:code  -> returns stored JSON outfit or 404
//   GET  /v1/health       -> { "ok": true }

const ALPHABET = "23456789ABCDEFGHJKLMNPQRSTUVWXYZ"; // 32 unambiguous chars (no 0/O/1/I)
const CODE_LEN = 12;
const MAX_BODY_BYTES = 1024;
const TTL_SECONDS = 180 * 24 * 60 * 60; // 180 days
const RATE_LIMIT_PER_HOUR = 10;
const RATE_WINDOW_SECONDS = 3600;

function json(data, status = 200, extraHeaders = {}) {
  return new Response(JSON.stringify(data), {
    status,
    headers: {
      "Content-Type": "application/json; charset=utf-8",
      "Cache-Control": "no-store",
      ...extraHeaders,
    },
  });
}

function generateCode() {
  const bytes = new Uint8Array(CODE_LEN);
  crypto.getRandomValues(bytes);
  let out = "";
  for (let i = 0; i < CODE_LEN; i++) {
    out += ALPHABET[bytes[i] & 31];
  }
  return out;
}

function normalizeCode(raw) {
  const cleaned = String(raw || "").replace(/[\s-]+/g, "").toUpperCase();
  if (cleaned.length !== CODE_LEN) return null;
  for (let i = 0; i < CODE_LEN; i++) {
    if (!ALPHABET.includes(cleaned[i])) return null;
  }
  return cleaned;
}

function formatCode(code) {
  return code.slice(0, 4) + "-" + code.slice(4, 8) + "-" + code.slice(8, 12);
}

async function readBoundedText(request, maxBytes) {
  const cl = request.headers.get("content-length");
  if (cl !== null) {
    const n = Number(cl);
    if (Number.isFinite(n) && n > maxBytes) {
      return { tooLarge: true, text: "" };
    }
  }
  if (!request.body) {
    return { tooLarge: false, text: "" };
  }
  const reader = request.body.getReader();
  const chunks = [];
  let total = 0;
  try {
    while (true) {
      const { done, value } = await reader.read();
      if (done) break;
      total += value.byteLength;
      if (total > maxBytes) {
        await reader.cancel();
        return { tooLarge: true, text: "" };
      }
      chunks.push(value);
    }
  } finally {
    reader.releaseLock();
  }
  const merged = new Uint8Array(total);
  let offset = 0;
  for (const c of chunks) {
    merged.set(c, offset);
    offset += c.byteLength;
  }
  return { tooLarge: false, text: new TextDecoder().decode(merged) };
}

function validateOutfit(obj) {
  if (!obj || typeof obj !== "object" || Array.isArray(obj)) {
    return { error: "Body must be a JSON object." };
  }
  const character = typeof obj.character === "string" ? obj.character.trim().toLowerCase() : "";
  if (!character || character.length > 24 || !/^[a-z0-9:_-]+$/.test(character)) {
    return { error: "Invalid character field." };
  }
  const name = typeof obj.name === "string" ? obj.name.trim() : "";
  if (!name || name.length > 48) {
    return { error: "Outfit name must be 1 to 48 characters." };
  }
  if (!Array.isArray(obj.items) || obj.items.length < 1 || obj.items.length > 64) {
    return { error: "Outfit must contain between 1 and 64 items." };
  }
  const items = [];
  for (const it of obj.items) {
    if (typeof it !== "number" || !Number.isInteger(it) || it <= 0 || it > 0xffffffff) {
      return { error: "Each item must be a positive 32-bit integer." };
    }
    items.push(it);
  }
  return { value: { v: 1, character, name, items } };
}

async function ipHash(ip) {
  const digest = await crypto.subtle.digest("SHA-256", new TextEncoder().encode(ip));
  const bytes = new Uint8Array(digest);
  let hex = "";
  for (let i = 0; i < 12; i++) {
    hex += bytes[i].toString(16).padStart(2, "0");
  }
  return hex;
}

async function checkRateLimit(request, env) {
  const ip = request.headers.get("CF-Connecting-IP") || "unknown";
  const hashed = await ipHash(ip);

  // 1. Native Workers Rate Limiting binding (instant burst protection, 10 writes / 60s)
  if (env.WRITE_LIMITER) {
    const { success } = await env.WRITE_LIMITER.limit({ key: hashed });
    if (!success) {
      return { allowed: false, retryAfter: 60 };
    }
  }

  // 2. Sustained hourly counter in KV (10 writes / hour)
  const bucket = Math.floor(Date.now() / (RATE_WINDOW_SECONDS * 1000));
  const key = "rl:" + hashed + ":" + bucket;
  const curRaw = await env.SHARES.get(key);
  const count = curRaw ? Number.parseInt(curRaw, 10) || 0 : 0;
  if (count >= RATE_LIMIT_PER_HOUR) {
    const resetSec = (bucket + 1) * RATE_WINDOW_SECONDS - Math.floor(Date.now() / 1000);
    return { allowed: false, retryAfter: Math.max(1, resetSec) };
  }
  await env.SHARES.put(key, String(count + 1), { expirationTtl: RATE_WINDOW_SECONDS });
  return { allowed: true, retryAfter: 0 };
}

export default {
  async fetch(request, env) {
    const url = new URL(request.url);
    const path = url.pathname;

    if (request.method === "GET" && path === "/v1/health") {
      return json({ ok: true });
    }

    if (request.method === "POST" && path === "/v1/share") {
      const { tooLarge, text } = await readBoundedText(request, MAX_BODY_BYTES);
      if (tooLarge) {
        return json({ error: "Payload exceeds 1 KB limit." }, 413);
      }
      let parsed;
      try {
        parsed = JSON.parse(text);
      } catch {
        return json({ error: "Invalid JSON body." }, 400);
      }
      const validated = validateOutfit(parsed);
      if (validated.error) {
        return json({ error: validated.error }, 400);
      }

      const rl = await checkRateLimit(request, env);
      if (!rl.allowed) {
        return json(
          { error: "Rate limit exceeded (10 shares per hour)." },
          429,
          { "Retry-After": String(rl.retryAfter) }
        );
      }

      let code = null;
      for (let attempt = 0; attempt < 5; attempt++) {
        const candidate = generateCode();
        const existing = await env.SHARES.get("outfit:" + candidate);
        if (existing === null) {
          code = candidate;
          break;
        }
      }
      if (!code) {
        return json({ error: "Could not allocate a share code. Please try again." }, 503);
      }

      await env.SHARES.put("outfit:" + code, JSON.stringify(validated.value), {
        expirationTtl: TTL_SECONDS,
      });

      return json(
        {
          code,
          formatted: formatCode(code),
          ttl_days: 180,
        },
        201
      );
    }

    if (request.method === "GET" && path.startsWith("/v1/share/")) {
      const rawCode = path.slice("/v1/share/".length);
      const code = normalizeCode(rawCode);
      if (!code) {
        return json({ error: "Share code not found." }, 404);
      }
      const stored = await env.SHARES.get("outfit:" + code);
      if (stored === null) {
        return json({ error: "Share code not found." }, 404);
      }
      return new Response(stored, {
        status: 200,
        headers: {
          "Content-Type": "application/json; charset=utf-8",
          "Cache-Control": "public, max-age=300",
        },
      });
    }

    return json({ error: "Not found." }, 404);
  },
};
