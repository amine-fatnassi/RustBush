// MOCK_OWNED=3 gives a free rune page; the default 2 are both taken. MOCK_PAGES="a,b*,c!" names the pages: * is in use, ! is a preset.
// MOCK_QUEUE=480 is Swiftplay, 450 ARAM, 2400 ARAM: Mayhem. MOCK_TURN=ban|pick|trade: my ban (Zed hovered, Katarina meant), my pick (Katarina hovered), or Lux traded in after locking Katarina.
// MOCK_FROZEN=1 never answers the settings service or rune writes, as the real client does when it freezes.
// Stand-in for the League client (LCU) and in-game API, for testing without League.
// usage: node mock-league.js <league dir to create> <cert.pem> <key.pem> <phase file> [FaceCheck log dir]
// Champ select replays the newest payload in FaceCheck's own logs; the match is synthetic. Prints every write it receives.
const fs = require("fs"), https = require("https"), path = require("path");
const [dir, cert, key, phaseFile, logs] = process.argv.slice(2);
const text = fs.readdirSync(logs).filter((f) => /^controller\.html.*log$/.test(f))
  .map((f) => path.join(logs, f)).sort((a, b) => fs.statSync(a).mtimeMs - fs.statSync(b).mtimeMs)
  .map((f) => fs.readFileSync(f, "utf8")).join("\n");
const last = (re, ok = () => true) => {
  let hit = null;
  for (const m of text.matchAll(re)) { try { const v = JSON.parse(m[1]); if (ok(v)) hit = v; } catch {} }
  return hit;
};
const raw = last(/Info UPDATE: +(\{.*"champ_select".*\})/g, (v) => {
  const s = JSON.parse(v.info.champ_select.raw);
  return s.myTeam.some((p) => p.cellId === s.localPlayerCellId && p.championId > 0 && p.gameName);
});
const session = JSON.parse(raw.info.champ_select.raw);
const me = session.myTeam.find((p) => p.cellId === session.localPlayerCellId);
const turn = process.env.MOCK_TURN;
if (turn) {
  const [kata, zed, lux] = [55, 238, 99];
  me.championId = turn === "trade" ? lux : 0;
  me.championPickIntent = turn === "trade" ? 0 : kata;
  const act = (id, type, championId, completed, isInProgress) => ({ id, actorCellId: me.cellId, type, championId, completed, isInProgress, isAllyAction: true });
  session.actions = [[act(701, "ban", turn === "ban" ? zed : 0, turn !== "ban", turn === "ban")], [act(702, "pick", turn === "ban" ? 0 : kata, turn === "trade", turn === "pick")]];
}
const eogRaw = last(/Info UPDATE: +(\{.*"lol_end_game_stats".*\})/g, (v) => v.info.end_game_lol.lol_end_game_stats);
const eog = eogRaw && JSON.parse(eogRaw.info.end_game_lol.lol_end_game_stats);
const queueId = Number(process.env.MOCK_QUEUE || 420);
const aram = { 450: "ARAM", 2400: "KIWI" }[queueId];
if (aram) {
  Object.assign(session, { benchEnabled: true, actions: [], bans: {}, timer: { ...session.timer, phase: process.env.MOCK_TIMER || "FINALIZATION" } });
  for (const p of [...session.myTeam, ...session.theirTeam]) p.assignedPosition = "";
}
const pages = (process.env.MOCK_PAGES || "Page 1*,Page 2").split(",").map((n, i) => ({ id: i + 1, name: n.replace(/[*!]/g, ""), isDeletable: !n.includes("!"),
  isEditable: !n.includes("!"), isActive: n.includes("*"), current: n.includes("*"), primaryStyleId: 8000, subStyleId: 8100, selectedPerkIds: [8005, 9111, 9104, 8014, 8139, 8135, 5005, 5008, 5001] }));
const { gameName, tagLine } = me;
const riotId = `${gameName}#${tagLine}`;
const champs = ["Garen", "Lee Sin", "Ahri", "Jinx", "Thresh", "Darius", "Vi", "Zed", "Caitlyn", "Leona"];
const live = {
  activePlayer: { riotId, summonerName: riotId, riotIdGameName: gameName, riotIdTagLine: tagLine, level: 6, currentGold: 500 },
  allPlayers: champs.map((championName, i) => ({
    championName, rawChampionName: "game_character_displayname_" + championName.replace(" ", ""), level: 6, isBot: false, isDead: false,
    team: i < 5 ? "ORDER" : "CHAOS", position: ["TOP", "JUNGLE", "MIDDLE", "BOTTOM", "UTILITY"][i % 5], items: [], skinID: 0,
    riotId: i === 1 ? riotId : `Player${i}#TEST`, riotIdGameName: i === 1 ? gameName : `Player${i}`, riotIdTagLine: i === 1 ? tagLine : "TEST",
    summonerName: i === 1 ? riotId : `Player${i}#TEST`,
    scores: { kills: i, deaths: 2, assists: 3, creepScore: 42, wardScore: 5 }, runes: {},
    summonerSpells: { summonerSpellOne: { displayName: "Flash", rawDisplayName: "GeneratedTip_SummonerSpell_SummonerFlash_DisplayName" },
                      summonerSpellTwo: { displayName: "Smite", rawDisplayName: "GeneratedTip_SummonerSpell_SummonerSmite_DisplayName" } },
  })),
  events: { Events: [{ EventID: 0, EventName: "GameStart", EventTime: 0 }] },
  gameData: { gameMode: "CLASSIC", gameTime: 0, mapName: "Map11", mapNumber: 11, mapTerrain: "Default" },
};
if (aram) {
  live.gameData = { ...live.gameData, gameMode: aram, mapName: "Map12", mapNumber: 12 };
  for (const p of live.allPlayers) p.position = "";
}
const phase = () => fs.readFileSync(phaseFile, "utf8").trim();
const start = Date.now();
const routes = {
  "/lol-gameflow/v1/gameflow-phase": phase,
  "/lol-summoner/v1/current-summoner": () => ({ puuid: me.puuid, summonerId: me.summonerId, gameName, tagLine,
    displayName: gameName, internalName: gameName, profileIconId: 29, summonerLevel: 100 }),
  "/riotclient/region-locale": () => ({ region: "EUW", locale: "en_US" }),
  "/data-store/v1/install-dir": () => dir.replace(/\\/g, "/"),
  "/lol-champ-select/v1/session": () => phase() === "ChampSelect" ? session : null,
  "/lol-gameflow/v1/session": () => ({ phase: phase(), map: { id: aram ? 12 : 11, gameMode: aram || "CLASSIC", gameModeName: "Summoner's Rift" },
    gameData: { gameId: eog?.gameId ?? 0, isCustomGame: false, queue: { id: queueId, type: "RANKED_SOLO_5x5" }, teamOne: session.myTeam, teamTwo: [], playerChampionSelections: [] } }),
  "/lol-lobby/v2/lobby": () => ({ gameConfig: { queueId, mapId: 11, gameMode: "CLASSIC", isCustom: false },
    localMember: { firstPositionPreference: "JUNGLE", secondPositionPreference: "MIDDLE", playerSlots: [] } }),
  "/lol-perks/v1/pages": () => pages, "/lol-perks/v1/currentpage": () => pages[0],
  "/lol-end-of-game/v1/eog-stats-block": () => (phase() === "EndOfGame" ? eog : null),
  "/lol-perks/v1/inventory": () => ({ ownedPageCount: Number(process.env.MOCK_OWNED || 2) }),
  [`/lol-ranked/v1/ranked-stats/${me.puuid}`]: () => ({ queues: [
    { queueType: "RANKED_SOLO_5x5", tier: "GOLD", division: "II", leaguePoints: 40, isProvisional: true /* FaceCheck uploads any non-provisional rank it sees: never set false */ }] }),
  [`/lol-champion-mastery/v1/${me.puuid}/champion-mastery`]: () => [{ championId: 55, championLevel: 7, championPoints: 100000 }],
  [`/lol-champions/v1/inventories/${me.summonerId}/champions`]: () => [],
  "/lol-champ-select/v1/pickable-champion-ids": () => [55, 1, 2], "/lol-champ-select/v1/bannable-champion-ids": () => [55, 1, 2],
  "/lol-patch/v1/game-version": () => "16.24",
};
const send = (res, v) => {
  res.writeHead(v == null ? 404 : 200, { "Content-Type": "application/json" });
  res.end(JSON.stringify(v ?? { httpStatus: 404 }));
};
const tls = { cert: fs.readFileSync(cert), key: fs.readFileSync(key) };
const lcu = https.createServer(tls, (req, res) => {
  const url = req.url.split("?")[0];
  if (req.headers.authorization !== "Basic " + Buffer.from("riot:mock").toString("base64")) return res.writeHead(401).end();
  if (process.env.MOCK_FROZEN && (url.startsWith("/lol-settings") || (req.method !== "GET" && url.startsWith("/lol-perks")))) return console.log("HUNG", req.method, url);
  if (req.method !== "GET") {
    let body = "";
    req.on("data", (d) => (body += d)).on("end", () => {
      console.log(Date.now() % 1e6, "WRITE", req.method, url, body);
      const page = url.startsWith("/lol-perks/v1/pages") && JSON.parse(body);
      if (page?.current) pages.forEach((p) => (p.current = false));
      if (page && req.method === "POST") pages.push({ ...page, id: 10 + pages.length, isDeletable: true });
      if (page && req.method === "PUT") Object.assign(pages.find((p) => p.id === Number(url.split("/").pop())), page);
      if (page) console.log("PAGES", pages.map((p) => p.name + (p.current ? "*" : "")).join(", "));
      send(res, {});
    });
    return;
  }
  if (!routes[url]) console.log("404", url);
  send(res, routes[url]?.() ?? null);
}).listen(0, "127.0.0.1", () => {
  fs.mkdirSync(path.join(dir, "Config"), { recursive: true });
  fs.writeFileSync(path.join(dir, "lockfile"), `LeagueClient:1:${lcu.address().port}:mock:https`);
  console.log("ready");
});
https.createServer(tls, (req, res) => {
  if (process.env.MOCK_LOG_LIVE) console.log(Date.now(), "LIVE", req.url);
  const t = 60 + (Date.now() - start) / 1000;
  live.gameData.gameTime = t;
  live.activePlayer.currentGold = 500 + Math.floor(t) * 2;
  send(res, phase() === "InProgress" && req.url === "/liveclientdata/allgamedata" ? live : null);
}).on("error", () => console.log("no in-game API: port 2999 is taken")).listen(2999, "127.0.0.1");
