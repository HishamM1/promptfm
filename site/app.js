const moodData = {
  "finally-fixed-it": {
    label: "Finally fixed it",
    identity: "DEBUGGER REDEEMED",
    song: "Don’t Stop Me Now",
    artist: "Queen",
    reason: "The build is green. You’re unstoppable.",
    frequency: "108.4 FM",
    colors: ["#c8ff00", "#ff694a", "#9d7bff"],
    style: "burst"
  },
  "debugging-hell": {
    label: "Debugging hell",
    identity: "STACK TRACE SAINT",
    song: "Numb",
    artist: "Linkin Park",
    reason: "You’ve changed the same three lines eleven times.",
    frequency: "93.7 FM",
    colors: ["#ff694a", "#a21d36", "#d9c6b5"],
    style: "distort"
  },
  "deep-focus": {
    label: "Deep focus",
    identity: "THE QUIET BUILDER",
    song: "Time",
    artist: "Hans Zimmer",
    reason: "No notifications. Just you and the architecture.",
    frequency: "82.6 FM",
    colors: ["#6ca9ff", "#9d7bff", "#d9e4ff"],
    style: "orbit"
  },
  "long-haul": {
    label: "Long-haul task",
    identity: "LONG-HAUL LOUNGE",
    song: "The Girl from Ipanema",
    artist: "Stan Getz & João Gilberto",
    reason: "A long migration. A little bossa. Plenty of room to think.",
    frequency: "76.4 FM",
    colors: ["#21ddcb", "#c8ff00", "#9d7bff"],
    style: "orbit"
  },
  "shipping-at-3-am": {
    label: "Shipping at 3 AM",
    identity: "MIDNIGHT DEPLOYER",
    song: "Nightcall",
    artist: "Kavinsky",
    reason: "Everyone’s asleep. Your deployment isn’t.",
    frequency: "03.00 FM",
    colors: ["#ff694a", "#9d7bff", "#1c52ad"],
    style: "night"
  },
  "everything-is-broken": {
    label: "Everything is broken",
    identity: "ERROR CODE POET",
    song: "Under Pressure",
    artist: "Queen & David Bowie",
    reason: "Every error arrived at once. Fix one thing. Then the next.",
    frequency: "50.0 FM",
    colors: ["#ff694a", "#d7d1c6", "#81283d"],
    style: "fracture"
  },
  "vibe-coding": {
    label: "Vibe coding",
    identity: "HAPPY ACCIDENT ENGINEER",
    song: "Midnight City",
    artist: "M83",
    reason: "You don’t entirely know where this is going. That’s the fun part.",
    frequency: "101.8 FM",
    colors: ["#e51de0", "#21ddcb", "#c8ff00"],
    style: "neon"
  },
  "creative-flow": {
    label: "Creative flow",
    identity: "IDEA FREQUENCY",
    song: "A Walk",
    artist: "Tycho",
    reason: "One good idea has become six. Keep following the signal.",
    frequency: "118.3 FM",
    colors: ["#21ddcb", "#c8ff00", "#9d7bff"],
    style: "flow"
  },
  "refactoring-my-life": {
    label: "Refactoring my life",
    identity: "THE CLEAN SLATE",
    song: "Everything In Its Right Place",
    artist: "Radiohead",
    reason: "One function at a time. The shape of the whole thing is coming back.",
    frequency: "97.2 FM",
    colors: ["#9d7bff", "#b8b6ad", "#c8ff00"],
    style: "grid"
  }
};

const providerData = {
  spotify: { name: "Spotify", base: "https://open.spotify.com/search/", type: "path" },
  "youtube-music": { name: "YouTube Music", base: "https://music.youtube.com/search", type: "q" },
  "apple-music": { name: "Apple Music", base: "https://music.apple.com/us/search", type: "term" },
  youtube: { name: "YouTube", base: "https://www.youtube.com/results", type: "search_query" },
  deezer: { name: "Deezer", base: "https://www.deezer.com/search/", type: "path" },
  tidal: { name: "TIDAL", base: "https://listen.tidal.com/search", type: "q" },
  anghami: { name: "Anghami", base: "https://play.anghami.com/search/", type: "path" }
};

const moodButtons = [...document.querySelectorAll(".mood-button")];
const providerSelect = document.querySelector("#music-provider");
const interactionStatus = document.querySelector("#interaction-status");
const trackLink = document.querySelector("#track-link");
const downloadButton = document.querySelector("#download-card");
const toast = document.querySelector("#toast");
let activeMoodId = "finally-fixed-it";
let toastTimeout;

function escapePathSegment(value) {
  return encodeURIComponent(value).replace(/[!'()*]/g, (character) => `%${character.charCodeAt(0).toString(16).toUpperCase()}`);
}

function buildProviderUrl(providerId, mood) {
  const provider = providerData[providerId];
  if (!provider) return providerData.spotify.base + escapePathSegment(`${mood.song} ${mood.artist}`);
  const query = `${mood.song} ${mood.artist}`;
  const url = new URL(provider.base);
  if (provider.type === "path") {
    url.pathname += escapePathSegment(query);
  } else {
    url.searchParams.set(provider.type, query);
  }
  return url.href;
}

function activeMoodFromUrl() {
  const id = new URLSearchParams(window.location.search).get("mood");
  return id && Object.prototype.hasOwnProperty.call(moodData, id) ? id : "finally-fixed-it";
}

function updateShareUrl(moodId) {
  const url = new URL(window.location.href);
  url.searchParams.set("mood", moodId);
  window.history.replaceState({}, "", `${url.pathname}${url.search}${url.hash}`);
}

function seededNumber(seed, index) {
  let value = 2166136261;
  const source = `${seed}-${index}`;
  for (const character of source) {
    value ^= character.charCodeAt(0);
    value = Math.imul(value, 16777619);
  }
  value += index * 0x6d2b79f5;
  value = Math.imul(value ^ (value >>> 15), value | 1);
  value ^= value + Math.imul(value ^ (value >>> 7), value | 61);
  return ((value ^ (value >>> 14)) >>> 0) / 4294967296;
}

function drawArtwork(canvas, moodId, mood) {
  if (!(canvas instanceof HTMLCanvasElement)) return;
  const context = canvas.getContext("2d");
  if (!context) return;
  const size = canvas.width;
  const [accent, secondary, third] = mood.colors;
  context.clearRect(0, 0, size, size);
  context.fillStyle = "#0b0c0f";
  context.fillRect(0, 0, size, size);

  const background = context.createLinearGradient(0, 0, size, size);
  background.addColorStop(0, "#171821");
  background.addColorStop(1, "#08090b");
  context.fillStyle = background;
  context.fillRect(0, 0, size, size);

  context.save();
  context.globalAlpha = 0.16;
  context.strokeStyle = third;
  context.lineWidth = 1;
  for (let x = -size; x < size * 2; x += 42) {
    context.beginPath();
    context.moveTo(x, 0);
    context.lineTo(x - size, size);
    context.stroke();
  }
  context.restore();

  const centerX = size * (mood.style === "night" ? 0.57 : 0.5);
  const centerY = size * 0.49;
  const radius = size * 0.29;
  const disc = context.createRadialGradient(centerX - radius * 0.15, centerY - radius * 0.18, radius * 0.05, centerX, centerY, radius);
  disc.addColorStop(0, secondary);
  disc.addColorStop(0.48, accent);
  disc.addColorStop(1, "#111216");
  context.fillStyle = disc;
  context.beginPath();
  context.arc(centerX, centerY, radius, 0, Math.PI * 2);
  context.fill();

  context.save();
  context.strokeStyle = "#f5f5f0b2";
  context.lineWidth = Math.max(1, size / 500);
  for (let ring = 0; ring < 8; ring += 1) {
    context.globalAlpha = 0.14 + ring * 0.027;
    context.beginPath();
    context.arc(centerX, centerY, radius * (0.23 + ring * 0.1), 0, Math.PI * 2);
    context.stroke();
  }
  context.restore();

  context.fillStyle = "#090a0c";
  context.beginPath();
  context.arc(centerX, centerY, radius * 0.095, 0, Math.PI * 2);
  context.fill();

  if (mood.style === "burst" || mood.style === "neon" || mood.style === "distort") {
    for (let index = 0; index < 34; index += 1) {
      const angle = (Math.PI * 2 * index) / 34;
      const inner = radius * (1.22 + seededNumber(moodId, index) * 0.1);
      const outer = inner + radius * (0.12 + seededNumber(moodId, index + 80) * 0.85);
      context.strokeStyle = index % 3 === 0 ? accent : secondary;
      context.globalAlpha = mood.style === "distort" && index % 2 === 0 ? 0.8 : 0.6;
      context.lineWidth = size / 170;
      context.beginPath();
      context.moveTo(centerX + Math.cos(angle) * inner, centerY + Math.sin(angle) * inner);
      context.lineTo(centerX + Math.cos(angle) * outer, centerY + Math.sin(angle) * outer);
      context.stroke();
    }
    context.globalAlpha = 1;
  }

  if (mood.style === "fracture") {
    context.strokeStyle = accent;
    context.lineWidth = size / 140;
    for (let index = 0; index < 7; index += 1) {
      const y = size * (0.18 + index * 0.1);
      context.beginPath();
      context.moveTo(size * 0.08, y);
      context.lineTo(size * (0.24 + seededNumber(moodId, index) * 0.13), y + size * 0.025);
      context.lineTo(size * (0.36 + seededNumber(moodId, index + 8) * 0.1), y - size * 0.05);
      context.lineTo(size * 0.9, y + size * 0.02);
      context.stroke();
    }
  }

  if (mood.style === "grid" || mood.style === "orbit") {
    context.strokeStyle = secondary;
    context.globalAlpha = 0.5;
    context.lineWidth = size / 500;
    const step = size / 12;
    for (let x = step; x < size; x += step) {
      context.beginPath();
      context.moveTo(x, 0);
      context.lineTo(x, size);
      context.stroke();
    }
    for (let y = step; y < size; y += step) {
      context.beginPath();
      context.moveTo(0, y);
      context.lineTo(size, y);
      context.stroke();
    }
    context.globalAlpha = 1;
  }

  if (mood.style === "night" || mood.style === "flow") {
    context.save();
    context.globalAlpha = 0.8;
    for (let index = 0; index < 48; index += 1) {
      const x = seededNumber(moodId, index) * size;
      const y = seededNumber(moodId, index + 101) * size;
      const pointSize = 1 + seededNumber(moodId, index + 202) * size / 100;
      context.fillStyle = index % 4 === 0 ? accent : "#f5f5f0";
      context.fillRect(x, y, pointSize, pointSize);
    }
    context.restore();
  }

  context.save();
  context.globalAlpha = 0.12;
  context.fillStyle = "#f5f5f0";
  for (let index = 0; index < size * 2; index += 1) {
    const x = seededNumber(moodId, index + 401) * size;
    const y = seededNumber(moodId, index + 802) * size;
    context.fillRect(x, y, 1, 1);
  }
  context.restore();
}

function renderWaveform(element, moodId) {
  if (!element) return;
  const count = element.classList.contains("hero-wave") ? 48 : 58;
  element.replaceChildren(...Array.from({ length: count }, (_, index) => {
    const bar = document.createElement("span");
    bar.style.setProperty("--bar-height", `${13 + seededNumber(moodId, index + 1200) * 80}%`);
    bar.style.setProperty("--wave-duration", `${0.55 + seededNumber(moodId, index + 1400) * 1.15}s`);
    bar.style.setProperty("--wave-delay", `${seededNumber(moodId, index + 1600) * -1.4}s`);
    return bar;
  }));
}

function renderMood(moodId, shouldUpdateUrl = true) {
  const mood = moodData[moodId];
  if (!mood) return;
  activeMoodId = moodId;
  document.documentElement.style.setProperty("--mood-accent", mood.colors[0]);
  document.querySelector("#mood-frequency").textContent = mood.frequency;
  document.querySelector("#mood-identity").textContent = mood.identity;
  document.querySelector("#mood-song").textContent = mood.song;
  document.querySelector("#mood-artist").textContent = mood.artist;
  document.querySelector("#mood-reason").textContent = mood.reason;
  document.querySelector("#mood-index").textContent = `${String.fromCharCode(65 + Object.keys(moodData).indexOf(moodId))} / ${String(Object.keys(moodData).length).padStart(2, "0")}`;
  document.querySelector("#sleeve-code").textContent = `SESSION—${mood.frequency.replace(/[^0-9]/g, "")}`;
  document.querySelector("#sleeve-preview").style.setProperty("--sleeve-a", mood.colors[0]);
  document.querySelector("#sleeve-preview").style.setProperty("--sleeve-b", mood.colors[1]);
  document.querySelector("#sleeve-preview").style.setProperty("--sleeve-c", mood.colors[2]);
  document.querySelector("#mood-art").setAttribute("aria-label", `Original ${mood.style} artwork for ${mood.label}`);
  moodButtons.forEach((button) => {
    const selected = button.dataset.mood === moodId;
    button.classList.toggle("is-active", selected);
    button.setAttribute("aria-pressed", String(selected));
  });
  const providerId = providerSelect.value;
  const provider = providerData[providerId];
  trackLink.href = buildProviderUrl(providerId, mood);
  trackLink.firstChild.textContent = `Find track on ${provider.name}`;
  document.querySelector("#provider-note").textContent = `${provider.name} search results. No track is auto-selected; playback is up to you.`;
  drawArtwork(document.querySelector("#mood-art"), moodId, mood);
  renderWaveform(document.querySelector("#mood-wave"), moodId);
  renderWaveform(document.querySelector("#hero-wave"), moodId);
  if (shouldUpdateUrl) updateShareUrl(moodId);
}

function showToast(message) {
  toast.textContent = message;
  toast.classList.add("is-visible");
  window.clearTimeout(toastTimeout);
  toastTimeout = window.setTimeout(() => toast.classList.remove("is-visible"), 2600);
}

function shareUrl() {
  const url = new URL(window.location.href);
  url.searchParams.set("mood", activeMoodId);
  return url.href;
}

async function copyText(value, successMessage) {
  try {
    await navigator.clipboard.writeText(value);
    showToast(successMessage);
  } catch {
    const input = document.createElement("textarea");
    input.value = value;
    input.setAttribute("readonly", "");
    input.style.position = "fixed";
    input.style.opacity = "0";
    document.body.append(input);
    input.select();
    const copied = document.execCommand("copy");
    input.remove();
    if (!copied) {
      interactionStatus.textContent = "Copy was blocked by this browser. Use Download sleeve instead.";
      return;
    }
    showToast(successMessage);
  }
}

function drawShareCard(moodId) {
  const mood = moodData[moodId];
  const size = 1200;
  const canvas = document.createElement("canvas");
  canvas.width = size;
  canvas.height = size;
  const context = canvas.getContext("2d");
  if (!context) throw new Error("Canvas is unavailable in this browser.");
  const [accent, secondary, third] = mood.colors;
  context.fillStyle = "#111316";
  context.fillRect(0, 0, size, size);
  context.fillStyle = "#08090b";
  context.fillRect(28, 28, size - 56, size - 56);
  context.strokeStyle = "#f5f5f02b";
  context.lineWidth = 2;
  context.strokeRect(28, 28, size - 56, size - 56);
  context.fillStyle = accent;
  context.font = "600 34px IBM Plex Sans, Arial, sans-serif";
  context.fillText("♫ PROMPTFM / SESSION SELECTS", 76, 105);
  context.fillStyle = "#909399";
  context.font = "24px IBM Plex Mono, monospace";
  context.fillText("YOUR CODING FREQUENCY", 78, 162);

  context.fillStyle = "#191622";
  context.fillRect(76, 203, 1048, 600);
  const art = document.createElement("canvas");
  art.width = 600;
  art.height = 600;
  drawArtwork(art, moodId, mood);
  context.drawImage(art, 524, 203, 600, 600);
  for (let index = 0; index < 39; index += 1) {
    const height = 84 + seededNumber(moodId, index + 2300) * 318;
    context.globalAlpha = 0.52 + seededNumber(moodId, index + 2400) * 0.48;
    context.fillStyle = index % 7 === 0 ? third : accent;
    context.fillRect(103 + index * 10.3, 503 - height / 2, 5.5, height);
  }
  context.globalAlpha = 1;

  context.fillStyle = secondary;
  context.font = "600 23px IBM Plex Mono, monospace";
  context.fillText(mood.identity, 80, 850);
  context.fillStyle = "#f5f5f0";
  const titleSize = mood.song.length > 31 ? 47 : mood.song.length > 20 ? 55 : 66;
  context.font = `800 ${titleSize}px Barlow Condensed, Impact, sans-serif`;
  context.fillText(mood.song, 76, 928, 1050);
  context.fillStyle = "#c9cac8";
  context.font = "500 31px IBM Plex Sans, Arial, sans-serif";
  context.fillText(mood.artist, 80, 974);
  context.fillStyle = "#a6a8a9";
  context.font = "24px IBM Plex Sans, Arial, sans-serif";
  wrapCanvasText(context, mood.reason, 80, 1030, 1000, 35, 2);
  context.strokeStyle = "#f5f5f02e";
  context.beginPath();
  context.moveTo(78, 1102);
  context.lineTo(1122, 1102);
  context.stroke();
  context.fillStyle = "#f5f5f0";
  context.font = "600 22px IBM Plex Mono, monospace";
  context.fillText("YOUR CODE HAS A SOUNDTRACK.", 80, 1152);
  context.fillStyle = accent;
  context.textAlign = "right";
  context.font = "16px IBM Plex Mono, monospace";
  const url = new URL(shareUrl());
  context.fillText(`${url.host}${url.pathname}?mood=${moodId}`, 1120, 1152, 575);
  context.textAlign = "left";
  return canvas;
}

function wrapCanvasText(context, text, x, y, maxWidth, lineHeight, maxLines) {
  const words = text.split(/\s+/);
  let line = "";
  let lineCount = 0;
  for (const word of words) {
    const next = line ? `${line} ${word}` : word;
    if (context.measureText(next).width > maxWidth && line) {
      context.fillText(line, x, y + lineCount * lineHeight, maxWidth);
      line = word;
      lineCount += 1;
      if (lineCount >= maxLines) break;
    } else {
      line = next;
    }
  }
  if (line && lineCount < maxLines) context.fillText(line, x, y + lineCount * lineHeight, maxWidth);
}

function canvasToBlob(canvas) {
  return new Promise((resolve, reject) => {
    canvas.toBlob((blob) => {
      if (!blob) {
        reject(new Error("This browser couldn’t create the image."));
        return;
      }
      resolve(blob);
    }, "image/png");
  });
}

async function downloadSleeve() {
  const mood = moodData[activeMoodId];
  const image = drawShareCard(activeMoodId);
  const blob = await canvasToBlob(image);
  const objectUrl = URL.createObjectURL(blob);
  const link = document.createElement("a");
  link.href = objectUrl;
  link.download = `promptfm-${activeMoodId}.png`;
  document.body.append(link);
  link.click();
  link.remove();
  window.setTimeout(() => URL.revokeObjectURL(objectUrl), 1000);
  showToast(`Your ${mood.label.toLowerCase()} sleeve is ready.`);
}

async function shareSoundtrack() {
  const mood = moodData[activeMoodId];
  const url = shareUrl();
  const shareData = {
    title: `My coding frequency: ${mood.label}`,
    text: `${mood.song} — ${mood.artist}. ${mood.reason} Find your coding soundtrack with PromptFM.`,
    url
  };
  if (typeof navigator.share !== "function") {
    await copyText(url, "Mood link copied. It opens directly to this soundtrack.");
    return;
  }
  try {
    if (typeof navigator.canShare === "function" && typeof File !== "undefined") {
      const blob = await canvasToBlob(drawShareCard(activeMoodId));
      const file = new File([blob], `promptfm-${activeMoodId}.png`, { type: "image/png" });
      if (navigator.canShare({ files: [file] })) {
        await navigator.share({ ...shareData, files: [file] });
        showToast("Your soundtrack sleeve is ready to share.");
        return;
      }
    }
    await navigator.share(shareData);
  } catch (error) {
    if (error instanceof DOMException && error.name === "AbortError") return;
    await copyText(url, "Sharing isn’t available here. Mood link copied instead.");
  }
}

function closeMenu() {
  const button = document.querySelector(".menu-toggle");
  const nav = document.querySelector(".site-nav");
  button.setAttribute("aria-expanded", "false");
  button.setAttribute("aria-label", "Open navigation");
  nav.classList.remove("is-open");
}

moodButtons.forEach((button, index) => {
  button.setAttribute("aria-keyshortcuts", String.fromCharCode(65 + index));
  button.addEventListener("click", () => renderMood(button.dataset.mood));
});
providerSelect.addEventListener("change", () => renderMood(activeMoodId, false));
document.querySelector("#copy-mood").addEventListener("click", () => copyText(shareUrl(), "Mood link copied. It opens directly to this soundtrack."));
document.querySelector("#share-mood").addEventListener("click", shareSoundtrack);
downloadButton.addEventListener("click", () => downloadSleeve().catch((error) => showToast(error.message)));

const menuButton = document.querySelector(".menu-toggle");
menuButton.addEventListener("click", () => {
  const expanded = menuButton.getAttribute("aria-expanded") === "true";
  menuButton.setAttribute("aria-expanded", String(!expanded));
  menuButton.setAttribute("aria-label", expanded ? "Open navigation" : "Close navigation");
  document.querySelector(".site-nav").classList.toggle("is-open", !expanded);
});
document.querySelectorAll(".site-nav a").forEach((link) => link.addEventListener("click", closeMenu));

document.querySelector("#visualizer-toggle").addEventListener("click", (event) => {
  const button = event.currentTarget;
  const paused = button.getAttribute("aria-pressed") === "true";
  document.body.classList.toggle("motion-paused", !paused);
  button.setAttribute("aria-pressed", String(!paused));
  button.setAttribute("aria-label", paused ? "Pause animations" : "Resume animations");
});

document.querySelector("#replay-session").addEventListener("click", () => {
  const terminal = document.querySelector(".session-terminal");
  terminal.classList.remove("replaying");
  void terminal.offsetWidth;
  terminal.classList.add("replaying");
  window.setTimeout(() => terminal.classList.remove("replaying"), 1800);
});

document.querySelector(".copy-button").addEventListener("click", (event) => {
  copyText(event.currentTarget.dataset.copy, "Install command copied.");
});

document.addEventListener("keydown", (event) => {
  if (event.key === "Escape") {
    closeMenu();
    return;
  }
  const moodGroup = document.querySelector(".mood-buttons");
  if (event.altKey || event.ctrlKey || event.metaKey || event.repeat || !moodGroup.contains(document.activeElement) || event.target instanceof HTMLInputElement || event.target instanceof HTMLSelectElement || event.target instanceof HTMLTextAreaElement) return;
  const index = "abcdefghi".indexOf(event.key.toLowerCase());
  if (index >= 0 && moodButtons[index]) {
    moodButtons[index].click();
  }
});

renderMood(activeMoodFromUrl(), false);
drawArtwork(document.querySelector("#hero-art"), "debugging-hell", moodData["debugging-hell"]);
renderWaveform(document.querySelector("#hero-wave"), "debugging-hell");
