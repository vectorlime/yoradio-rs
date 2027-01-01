"use strict";

const POLL_MS = 3000;
const MESSAGE_MS = 5000;
/// The radio tries a network for 15 seconds and may know several.
const JOIN_MS = 60000;
const CATALOGUE = ["de1", "fi1", "de2"].map((name) => `https://${name}.api.radio-browser.info/json`);
const CATALOGUE_MS = 10000;
/// What the decoders of the radio play.
const CODECS = ["MP3", "AAC", "AAC+", "FLAC", "OGG", "OPUS"];
const PODCASTS = "https://itunes.apple.com/search";
const TOWNS = "https://geocoding-api.open-meteo.com/v1/search";
const MAX_TOWNS = 10;
/// Questions to the catalogue at the same time.
const QUESTIONS = 4;
const ASKED = 100;
const SHOWN = 20;

const SVG = "http://www.w3.org/2000/svg";

const $ = (id) => document.getElementById(id);
let text = TEXTS.en;
let state = { revision: -1, stations: [], podcasts: [], networks: [], place: null, max_text: 0 };
let now = { station: null, playing: false };
let onlyFavorites = false;
/// Index of the station in the editor, `null` for a new one.
let edited = null;
let imported = [];
let messageTimer = 0;
let volumeTimer = 0;
/// Until when a new Wi-Fi network may take to answer.
let joiningUntil = 0;
let searches = 0;
/// Name and picture that the player shows.
let shownArt = null;

// ---- the radio

class Refused extends Error {}

async function ask(path, body) {
  const options = body === undefined ? {} : {
    method: "POST", headers: { "Content-Type": "application/json" }, body: JSON.stringify(body),
  };
  let response;
  try {
    response = await fetch(path, { ...options, signal: AbortSignal.timeout(10000) });
  } catch {
    throw new Refused(text.lost);
  }
  if (response.ok) return response.json();
  if (response.status === 409) {
    await load();
    throw new Refused(text.changed);
  }
  throw new Refused(response.status === 500 ? text.failed : text.refused);
}

/// Runs what a button does and shows why it did not work.
async function attempt(action) {
  try {
    await action();
    return true;
  } catch (error) {
    if (!(error instanceof Refused)) throw error;
    say(error.message);
    return false;
  }
}

async function load() {
  show(await ask("/api/state"));
}

const saveStations = (stations) =>
  attempt(async () => show(await ask("/api/stations", { revision: state.revision, stations })));

const saveNetworks = (networks) =>
  attempt(async () => {
    show(await ask("/api/networks", networks));
    joiningUntil = Date.now() + JOIN_MS;
    showConnection();
  });

async function poll() {
  try {
    now = await ask("/api/playing");
    if (now.revision !== state.revision) await load();
    showPlaying();
  } catch (error) {
    if (!(error instanceof Refused)) throw error;
    $("song").textContent = error.message;
  }
}

// ---- what is on the page

function element(tag, properties, ...children) {
  const node = Object.assign(document.createElement(tag), properties);
  node.append(...children);
  return node;
}

/// One of the symbols at the top of the page.
function glyph(name) {
  const svg = document.createElementNS(SVG, "svg");
  const use = document.createElementNS(SVG, "use");
  use.setAttribute("href", `#icon-${name}`);
  svg.setAttribute("class", "glyph");
  svg.setAttribute("aria-hidden", "true");
  svg.append(use);
  return svg;
}

function label(button, words) {
  button.title = words;
  button.setAttribute("aria-label", words);
}

function setIcon(button, name, words) {
  button.replaceChildren(glyph(name));
  label(button, words);
}

function icon(name, words, action, on) {
  const button = element("button", { type: "button", className: "icon", onclick: action });
  setIcon(button, name, words);
  button.classList.toggle("on", Boolean(on));
  return button;
}

/// The picture, or the first letter of the name while there is none.
function avatar(name, picture) {
  const letter = name.match(/[\p{L}\p{N}]/u)?.[0].toUpperCase() ?? "♪";
  const node = element("span", { className: "avatar", ariaHidden: "true" }, letter);
  const hue = [...name].reduce((sum, sign) => (sum * 31 + sign.codePointAt(0)) % 360, 0);
  node.style.setProperty("--hue", hue);
  if (picture) {
    const image = element("img", { alt: "", loading: "lazy", src: picture });
    image.onload = () => node.classList.add("loaded");
    image.onerror = () => image.remove();
    node.append(image);
  }
  node.append(element("span", { className: "bars" },
    element("i", {}), element("i", {}), element("i", {})));
  return node;
}

function say(message) {
  $("message").textContent = message;
  clearTimeout(messageTimer);
  messageTimer = setTimeout(() => { $("message").textContent = ""; }, MESSAGE_MS);
}

function translate() {
  document.documentElement.lang = state.language;
  for (const node of document.querySelectorAll("[data-text]")) {
    node.textContent = text[node.dataset.text];
  }
  for (const node of document.querySelectorAll("[data-hint]")) {
    node.placeholder = text[node.dataset.hint];
    node.setAttribute("aria-label", node.placeholder);
  }
  label($("only"), text.favorites);
  label($("previous"), text.previous);
  label($("next"), text.next);
  label($("more").firstElementChild, text.more);
  $("volume").setAttribute("aria-label", text.volume);
  $("genres").replaceChildren(...Object.values(text.genres).map((genre) =>
    element("button", { type: "button", onclick: () => { $("words").value = genre; search(); } }, genre)));
}

function show(next) {
  const language = state.language;
  state = next;
  if (state.language !== language) {
    text = TEXTS[state.language];
    translate();
  }
  showStations();
  showPodcasts();
  showNetworks();
  showPlace();
  showPlaying();
}

function showPlaying() {
  $("station").textContent = now.name || "";
  $("song").textContent = [now.artist, now.title].filter(Boolean).join(" – ");
  setIcon($("play"), now.playing ? "stop" : "play", now.playing ? text.stop : text.play);
  document.body.classList.toggle("playing", now.playing);
  document.body.classList.toggle("leveling", now.leveling);
  showArt();
  if (!volumeTimer && document.activeElement !== $("volume")) $("volume").value = now.volume;
  $("percent").textContent = `${$("volume").value}%`;
  for (const row of $("list").children) {
    row.classList.toggle("current", Number(row.dataset.number) === now.station);
  }
  showConnection();
}

function showArt() {
  const name = now.name || "";
  const picture = state.stations[now.station - 1]?.logo
    || state.podcasts.find((podcast) => podcast.name === name)?.picture || "";
  const art = `${name}\n${picture}`;
  // The same picture again would flicker.
  if (art === shownArt) return;
  shownArt = art;
  $("art").replaceChildren(avatar(name, picture));
  $("backdrop").hidden = true;
  if (picture) $("backdrop").src = picture;
  else $("backdrop").removeAttribute("src");
}

$("backdrop").onload = () => { $("backdrop").hidden = false; };

function showStations() {
  const rows = state.stations.flatMap((station, index) => {
    if (onlyFavorites && !station.favorite) return [];
    const row = element("li", {},
      element("span", { className: "number" }, String(index + 1)),
      avatar(station.name, station.logo),
      element("button", { type: "button", className: "title", onclick: () => play(index + 1) },
        station.name, station.volume
          ? element("small", {}, `${text.correction}: ${station.volume > 0 ? "+" : "−"}${Math.abs(station.volume)}`,
            element("span", { className: "leveled" }, text.noEffect))
          : ""),
      icon("star", text.favorite, () => {
        const stations = structuredClone(state.stations);
        stations[index].favorite = !station.favorite;
        saveStations(stations);
      }, station.favorite),
      icon("edit", text.edit, () => openEditor(index)));
    row.dataset.number = index + 1;
    return [row];
  });
  $("list").replaceChildren(...rows);
  $("empty").hidden = rows.length > 0;
  $("only").setAttribute("aria-pressed", onlyFavorites);
}

/// A line with a button that asks once more before it removes something.
function removable(name, picture, action) {
  const remove = icon("remove", text.remove, () => {
    if (remove.title === text.sure) return action();
    label(remove, text.sure);
    remove.classList.add("danger");
    say(text.sure);
  });
  return element("li", {}, picture, element("span", { className: "title" }, name), remove);
}

function showNetworks() {
  $("networks").replaceChildren(...state.networks.map((name, index) =>
    removable(name, glyph("wifi"), () => saveNetworks(known().toSpliced(index, 1)))));
}

function showPodcasts() {
  $("chosen").replaceChildren(...state.podcasts.map(({ name, picture }, index) =>
    removable(name, avatar(name, picture),
      () => savePodcasts(state.podcasts.toSpliced(index, 1)))));
  if (!$("offered").hasChildNodes()) $("shows").textContent = text.howToHear;
}

function showConnection() {
  const connection = $("connection");
  if (now.address) {
    connection.textContent = `${text.online}http://${now.address}`;
  } else if (Date.now() < joiningUntil) {
    connection.textContent = text.waiting;
  } else {
    connection.textContent = joiningUntil ? text.wrong : text.notConnected;
  }
}

/// The saved networks without a change to their passwords.
const known = () => state.networks.map((name) => ({ name, password: null }));

// ---- the player

function play(station) {
  $("sample").pause();
  return attempt(async () => {
    await ask("/api/play", { station });
    await poll();
  });
}

$("play").onclick = () => {
  $("sample").pause();
  return attempt(async () => {
    await ask(now.playing ? "/api/stop" : "/api/resume", {});
    await poll();
  });
};

for (const id of ["previous", "next"]) {
  $(id).onclick = () => {
    $("sample").pause();
    return attempt(async () => {
      await ask(`/api/${id}`, {});
      await poll();
    });
  };
}

$("volume").oninput = () => {
  $("percent").textContent = `${$("volume").value}%`;
  clearTimeout(volumeTimer);
  volumeTimer = setTimeout(() => {
    volumeTimer = 0;
    attempt(() => ask("/api/volume", { volume: Number($("volume").value) }));
  }, 150);
};

for (const button of document.querySelectorAll("nav button")) {
  button.onclick = () => {
    for (const other of document.querySelectorAll("nav button")) {
      other.setAttribute("aria-current", other === button);
      $(other.dataset.tab).hidden = other !== button;
    }
    $("sample").pause();
  };
}

// ---- the list

// The menu closes after a choice and after a click beside it.
document.addEventListener("click", ({ target }) => {
  if (!target.closest("summary")) $("more").open = false;
});

$("only").onclick = () => {
  onlyFavorites = !onlyFavorites;
  showStations();
  showPlaying();
};

const bytes = (string) => new TextEncoder().encode(string).length;

/// Fits into the list of the radio.
function suits({ name, url }) {
  return name !== "" && bytes(name) <= state.max_text && isAddress(url);
}

const isAddress = (url) => /^https?:\/\/[!-~]+$/i.test(url) && bytes(url) <= state.max_text;

/// An empty text when the radio cannot show it.
function usable(logo) {
  const address = (logo ?? "").trim();
  return isAddress(address) && !/\.(ico|svg|webp|gif)(\?|$)/i.test(address) ? address : "";
}

/// Line breaks and tabs separate the fields in the memory of the radio.
const clean = (name) => name.replace(/\p{Cc}+/gu, " ").trim();

function openEditor(index) {
  edited = index;
  const station = state.stations[index] ?? { name: "", url: "", volume: 0, logo: "" };
  const count = state.stations.length;
  $("name").value = station.name;
  $("url").value = station.url;
  $("logo").value = station.logo;
  $("correction").value = station.volume;
  $("position").max = index === null ? count + 1 : count;
  $("position").value = index === null ? count + 1 : index + 1;
  $("remove").hidden = index === null;
  $("remove").textContent = text.remove;
  $("editor").showModal();
}

$("add").onclick = () => openEditor(null);
$("cancel").onclick = () => $("editor").close();

$("edit").onsubmit = async (event) => {
  event.preventDefault();
  const stations = structuredClone(state.stations);
  const [old] = edited === null ? [{ favorite: false }] : stations.splice(edited, 1);
  const station = {
    ...old, name: clean($("name").value), url: $("url").value.trim(),
    volume: Number($("correction").value), logo: $("logo").value.trim(),
  };
  if (!suits(station) || (station.logo && !isAddress(station.logo))) return say(text.unsuitable);
  stations.splice(Number($("position").value) - 1, 0, station);
  if (await saveStations(stations)) $("editor").close();
};

$("remove").onclick = async () => {
  if ($("remove").textContent !== text.sure) {
    $("remove").textContent = text.sure;
    return;
  }
  if (await saveStations(state.stations.toSpliced(edited, 1))) $("editor").close();
};

// ---- playlists

/// Reads M3U, PLS and the list of the radio itself. Names may be missing.
function parsePlaylist(content) {
  const lines = content.replace(/^\uFEFF/, "").split(/\r?\n/);
  const isUrl = (line) => /^https?:\/\//i.test(line);
  if (/^\s*\[playlist\]/i.test(content)) {
    const entries = new Map();
    for (const line of lines) {
      const [, key, number, value] = line.match(/^\s*(File|Title)(\d+)\s*=\s*(.*)$/i) ?? [];
      if (!key) continue;
      const entry = entries.get(number) ?? { name: "", url: "" };
      entry[key.toLowerCase() === "file" ? "url" : "name"] = value.trim();
      entries.set(number, entry);
    }
    return [...entries.values()].filter(({ url }) => url);
  }
  const stations = [];
  let name = "";
  let logo = "";
  for (const line of lines.map((line) => line.trim())) {
    const fields = line.split("\t");
    if (line.startsWith("#EXTINF:")) {
      // Attributes in front of the name may contain commas inside quotes.
      logo = line.match(/tvg-logo="([^"]*)"/i)?.[1] ?? "";
      name = line.replace(/"[^"]*"/g, "").replace(/^[^,]*,?/, "").trim();
    } else if (fields.length > 1 && isUrl(fields[1])) {
      const volume = Math.max(-64, Math.min(64, Number.parseInt(fields[2], 10) || 0));
      stations.push({ name: fields[0], url: fields[1], volume, logo: fields[4] });
    } else if (isUrl(line)) {
      stations.push({ name, url: line, logo });
      name = "";
      logo = "";
    }
  }
  return stations;
}

/// Without repetitions; the address stands in for a missing name.
function prepare(stations) {
  const seen = new Set();
  return stations.flatMap(({ name, url, volume = 0, logo }) => {
    const station = {
      name: clean(name) || url, url: url.trim(), volume, favorite: false, logo: usable(logo),
    };
    if (!suits(station) || seen.has(station.url)) return [];
    seen.add(station.url);
    return [station];
  });
}

/// UTF-8, or the old encoding of Russian files.
function decode(buffer) {
  try {
    return new TextDecoder("utf-8", { fatal: true }).decode(buffer);
  } catch {
    return new TextDecoder("windows-1251").decode(buffer);
  }
}

$("import").onclick = () => $("file").click();
$("file").onchange = async () => {
  const [file] = $("file").files;
  if (!file) return;
  const all = parsePlaylist(decode(await file.arrayBuffer()));
  $("file").value = "";
  imported = prepare(all);
  if (imported.length === 0) return say(text.unreadable);
  const skipped = all.length - imported.length;
  $("count").textContent =
    `${text.count}${imported.length}${skipped ? `. ${text.skipped}${skipped}` : ""}`;
  $("importer").showModal();
};
$("keep").onclick = () => $("importer").close();
$("append").onclick = async () => {
  const urls = new Set(state.stations.map(({ url }) => url));
  const added = imported.filter(({ url }) => !urls.has(url));
  if (await saveStations([...state.stations, ...added])) $("importer").close();
};
$("replace").onclick = async () => {
  // A star stays with its station.
  const favorites = new Set(state.stations.filter((s) => s.favorite).map(({ url }) => url));
  const stations = imported.map((s) => ({ ...s, favorite: favorites.has(s.url) }));
  if (await saveStations(stations)) $("importer").close();
};

$("export").onclick = () => {
  const entries = state.stations.map(({ name, url, logo }) =>
    `#EXTINF:-1${logo ? ` tvg-logo="${logo.replaceAll('"', "%22")}"` : ""},${name}\n${url}\n`);
  const url = URL.createObjectURL(new Blob(["#EXTM3U\n", ...entries], { type: "audio/x-mpegurl" }));
  element("a", { href: url, download: "yoradio.m3u" }).click();
  setTimeout(() => URL.revokeObjectURL(url), 1000);
};

// ---- the catalogue

/// The servers are copies of each other: the next one is asked when one does not answer.
async function catalogue(path) {
  for (const server of CATALOGUE) {
    try {
      const response = await fetch(server + path, { signal: AbortSignal.timeout(CATALOGUE_MS) });
      if (response.ok) return await response.json();
    } catch {
      continue;
    }
  }
  throw new Refused(text.offline);
}

/// The code of a country in the language of the page or in English.
function countryCode(words) {
  const letters = [..."ABCDEFGHIJKLMNOPQRSTUVWXYZ"];
  const languages = [state.language, "en"].map((language) =>
    new Intl.DisplayNames([language], { type: "region", fallback: "none" }));
  const code = letters.flatMap((a) => letters.map((b) => a + b)).find((code) =>
    languages.some((names) => names.of(code)?.toLowerCase() === words));
  // Former countries have the names of their successors: DD becomes DE.
  return code && new Intl.Locale(`und-${code}`).region;
}

function criterion(words) {
  const lower = words.toLowerCase();
  const genre = Object.entries(text.genres).find(([tag, name]) =>
    tag === lower || name.toLowerCase() === lower);
  if (genre) return { tag: genre[0] };
  const country = countryCode(lower);
  return country ? { countrycode: country } : { name: words };
}

async function search() {
  const words = $("words").value.trim();
  if (!words) return;
  const run = ++searches;
  $("sample").pause();
  $("found").replaceChildren();
  $("result").textContent = text.searching;
  const query = new URLSearchParams({
    ...criterion(words), hidebroken: true, order: "clickcount", reverse: true, limit: ASKED,
  });
  let answer = [];
  const worked = await attempt(async () => { answer = await catalogue(`/stations/search?${query}`); });
  // Another search has started in the meantime.
  if (run !== searches) return;
  const playable = answer.filter((s) => s.lastcheckok === 1 && s.hls === 0 && CODECS.includes(s.codec));
  const details = new Map(playable.map((s) => [(s.url_resolved || s.url).trim(), s]));
  const stations = prepare(playable.map((s) =>
    ({ name: s.name, url: s.url_resolved || s.url, logo: s.favicon })));
  $("found").replaceChildren(...stations.slice(0, SHOWN).map((station) =>
    foundRow(station, details.get(station.url))));
  if (worked) $("result").textContent = stations.length ? text.found : text.nothing;
  else $("result").textContent = text.offline;
}

function foundRow(station, { codec, bitrate, countrycode }) {
  const detail = [countrycode, codec, bitrate ? `${bitrate} kbps` : ""].filter(Boolean).join(" · ");
  const listen = icon("play", text.listen, () => sample(station.url, listen));
  const isKnown = () => state.stations.some(({ url }) => url === station.url);
  const add = icon(isKnown() ? "check" : "add", isKnown() ? text.known : text.add, async () => {
    if (isKnown()) return say(text.known);
    if (!await saveStations([...state.stations, station])) return;
    markAdded(add);
  });
  return element("li", {}, avatar(station.name, station.logo),
    element("span", { className: "title" }, station.name, element("small", {}, detail)), listen, add);
}

function markAdded(button) {
  setIcon(button, "check", text.known);
  say(text.added);
}

/// Looks for the logos of the stations that have none.
$("logos").onclick = () => attempt(async () => {
  $("logos").disabled = true;
  say(text.searching);
  try {
    const logos = new Map();
    const waiting = state.stations.filter(({ logo }) => !logo).map(({ url }) => url);
    const work = async () => {
      for (let url = waiting.pop(); url; url = waiting.pop()) {
        const found = await catalogue(`/stations/byurl?${new URLSearchParams({ url })}`);
        const logo = found.map(({ favicon }) => usable(favicon)).find(Boolean);
        if (logo) logos.set(url, logo);
      }
    };
    await Promise.all(Array.from({ length: QUESTIONS }, work));
    const stations = state.stations.map((s) => ({ ...s, logo: s.logo || logos.get(s.url) || "" }));
    if (logos.size === 0 || await saveStations(stations)) say(text.logosFound + logos.size);
  } finally {
    $("logos").disabled = false;
  }
});

let sampled = null;

function sample(url, button) {
  const audio = $("sample");
  if (sampled === button) return audio.pause();
  audio.pause();
  sampled = button;
  setIcon(button, "stop", text.stop);
  audio.src = url;
  audio.play().catch((error) => {
    // Aborted by the next click.
    if (error.name === "AbortError" || sampled !== button) return;
    endSample();
    say(text.silent);
  });
}

/// Also ends the download.
function endSample() {
  if (!sampled) return;
  setIcon(sampled, "play", text.listen);
  sampled = null;
  $("sample").removeAttribute("src");
  $("sample").load();
}

$("sample").onpause = endSample;
$("query").onsubmit = (event) => {
  event.preventDefault();
  search();
};

// ---- the podcasts

const savePodcasts = (podcasts) =>
  attempt(async () => show(await ask("/api/podcasts", podcasts)));

/// Podcasts with these words in the catalogue of Apple; `null` when it does not answer.
async function findPodcasts(term) {
  const query = new URLSearchParams({ media: "podcast", term, limit: SHOWN });
  if (state.language === "ru") query.set("country", "RU");
  try {
    const response = await fetch(`${PODCASTS}?${query}`, { signal: AbortSignal.timeout(CATALOGUE_MS) });
    if (!response.ok) return null;
    const { results } = await response.json();
    return results.map((found) => ({
      name: (found.collectionName ?? "").trim(), feed: found.feedUrl ?? "",
      picture: usable(found.artworkUrl600), author: found.artistName ?? "",
    }));
  } catch {
    return null;
  }
}

$("topic").onsubmit = async (event) => {
  event.preventDefault();
  const words = $("podcast").value.trim();
  if (!words) return;
  const run = ++searches;
  $("offered").replaceChildren();
  $("shows").textContent = text.searching;
  const own = isAddress(words) && URL.canParse(words);
  const podcasts = own
    ? [{ name: new URL(words).hostname, feed: words, picture: "", author: words }]
    : await findPodcasts(words);
  // Another search has started in the meantime.
  if (run !== searches) return;
  const usual = (podcasts ?? []).filter(({ name, feed }) => suits({ name, url: feed }));
  $("offered").replaceChildren(...usual.map(offeredRow));
  if (podcasts === null) $("shows").textContent = text.offline;
  else $("shows").textContent = usual.length ? text.howToHear : text.nothing;
};

function offeredRow({ name, feed, picture, author }) {
  const isKnown = () => state.podcasts.some((podcast) => podcast.feed === feed);
  const add = icon(isKnown() ? "check" : "add", isKnown() ? text.known : text.add, async () => {
    if (isKnown()) return say(text.known);
    if (await savePodcasts([...state.podcasts, { name, feed, picture }])) markAdded(add);
  });
  return element("li", {}, avatar(name, picture),
    element("span", { className: "title" }, name, element("small", {}, author)), add);
}

// ---- the weather

const savePlace = (place) => attempt(async () => show(await ask("/api/place", place)));

function showPlace() {
  $("place").textContent = state.place === null ? text.noPlace : text.weatherIn + state.place;
  $("forget").hidden = state.place === null;
}

$("forget").onclick = () => savePlace(null);

$("city").onsubmit = async (event) => {
  event.preventDefault();
  const name = $("town").value.trim();
  if (!name) return;
  const run = ++searches;
  $("places").replaceChildren();
  $("towns").textContent = text.searching;
  const query = new URLSearchParams({ name, count: MAX_TOWNS, language: state.language });
  let towns = null;
  try {
    const response = await fetch(`${TOWNS}?${query}`, { signal: AbortSignal.timeout(CATALOGUE_MS) });
    // Without the list when there is no such town.
    if (response.ok) towns = (await response.json()).results ?? [];
  } catch {
    towns = null;
  }
  // Another search has started in the meantime.
  if (run !== searches) return;
  $("towns").textContent = towns === null ? text.noTowns : towns.length ? "" : text.nothing;
  $("places").replaceChildren(...(towns ?? []).map((town) => {
    const choose = async () => {
      const { name, latitude, longitude } = town;
      if (await savePlace({ name, latitude, longitude })) $("places").replaceChildren();
    };
    const detail = [town.admin1, town.country].filter(Boolean).join(", ");
    return element("li", {},
      element("button", { type: "button", className: "title", onclick: choose },
        town.name, element("small", {}, detail)));
  }));
};

// ---- Wi-Fi

$("network").onsubmit = async (event) => {
  event.preventDefault();
  const network = { name: $("ssid").value, password: $("key").value };
  const others = known().filter(({ name }) => name !== network.name);
  if (await saveNetworks([network, ...others])) {
    $("ssid").value = "";
    $("key").value = "";
  }
};

// ---- the start

async function start() {
  text = TEXTS[navigator.language.startsWith("ru") ? "ru" : "en"];
  state.language = "";
  await attempt(load);
  await poll();
  // Without a connection the Wi-Fi network comes first.
  const tab = now.address === null ? "wifi" : "stations";
  document.querySelector(`[data-tab="${tab}"]`).click();
  for (;;) {
    await new Promise((resolve) => setTimeout(resolve, POLL_MS));
    if (!document.hidden) await poll();
  }
}

start();
