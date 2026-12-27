import assert from "node:assert/strict";

const base = new URL(process.env.AETHER_IGDB_PROXY_URL);
assert.equal(base.protocol, "https:");
assert(!base.username && !base.password && !base.search && !base.hash);
const origin = base.href.replace(/\/+$/, "");

async function query(route, body) {
  const response = await fetch(`${origin}/v4/${route}`, {
    method: "POST",
    body,
    redirect: "error",
    signal: AbortSignal.timeout(20000),
  });
  assert(response.ok, `IGDB proxy request failed (HTTP ${response.status})`);
  const result = await response.json();
  assert(Array.isArray(result));
  return result;
}

try {
  const games = await query("games", 'search "The Witcher 3: Wild Hunt"; fields name,summary,cover.image_id,artworks.image_id,screenshots.image_id; limit 20;');
  const game = games.find(item => item.name === "The Witcher 3: Wild Hunt");
  assert(Number.isSafeInteger(game?.id) && game.id > 0, "IGDB title missing");
  const times = await query("game_time_to_beats", `fields hastily,normally,completely; where game_id = ${game.id}; limit 1;`);
  assert(["hastily", "normally", "completely"].some(field => times[0]?.[field] > 0), "IGDB returned no estimates");
  console.log("IGDB proxy: verified");
} catch (error) {
  console.error("IGDB proxy verification failed.", error instanceof assert.AssertionError ? error.message : "");
  process.exitCode = 1;
}
