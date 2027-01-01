// The language, the boxes that open, the Copy buttons, and the cart.

// Name, what is saved, how it comes back on Linux, and on Windows.
const englishBoxes = [
  ["Files", "Documents, Desktop, Pictures and Downloads, or any folders you list. Unchanged data is stored only once.", "Into the same folders, even if your Linux calls them Dokumente or Descargas.", "Into the same folders, even if Windows moved them into OneDrive."],
  ["Apps", "Every app winget can reinstall, plus a list of the ones it cannot.", "From Flathub, if the same app is there. The rest becomes a checklist with suggestions.", "winget installs the latest versions. The rest becomes a checklist."],
  ["Wi-Fi", "Your saved networks and their passwords. They are stored only inside the encrypted backup.", "Added to NetworkManager, which most desktops use.", "Added back to Windows, ready to connect."],
  ["Fonts", "Fonts you or your apps added. The ones that come with Windows are skipped.", "Installed for you, in every app.", "Installed and registered."],
  ["Theme", "Wallpaper, accent color, and light or dark mode.", "Applied on GNOME and KDE Plasma. Cinnamon gets the wallpaper.", "Applied right away."],
  ["Defaults", "Which app opens which link and file type.", "As a list of what you used. Linux has its own apps for most of it.", "As a checklist. Windows only lets you change these yourself."],
];

const english = {
  copy: "Copy",
  copied: "Copied",
  "goes-in": "What goes in",
  "back-linux": "On Linux",
  "back-windows": "On a fresh Windows",
};

const list = document.querySelector(".boxes");
const slips = document.querySelector(".slips");
const language = document.getElementById("language");
let opened = 0;

/** A text in the chosen language, or in English. */
function t(key) {
  return translations[language.value]?.[key] ?? english[key];
}

// Remember the English page, so that it can come back.
const marked = [...document.querySelectorAll("[data-t]")].map((element) => ({
  element,
  html: element.innerHTML,
  links: [...element.querySelectorAll("a")].map((a) => a.getAttribute("href")),
}));

/** Turns the notation in lang.js into HTML. */
function markup(text, links) {
  return text
    .replace(/\[(.+?)\]\((\d)\)/g, (_, label, i) => `<a href="${links[i]}">${label}</a>`)
    .replace(/\{(.+?)\}/g, '<span class="nobr">$1</span>')
    .replace(/`(.+?)`/g, "<code>$1</code>");
}

// Draw a box and its description for each entry. Style lives in style.css.
function drawBoxes() {
  list.innerHTML = slips.innerHTML = "";
  const boxes = translations[language.value]?.boxes ?? englishBoxes;
  boxes.forEach(([name, saved, linux, windows], i) => {
    list.insertAdjacentHTML("beforeend", `
    <button class="box" type="button" role="tab" id="box-${i}" aria-controls="slip-${i}" aria-label="${name}">
      <svg viewBox="0 -34 140 142" aria-hidden="true">
        <path class="dark" d="M10 32 L30 12 H110 L130 32 Z"/>
        <path class="flap l" d="M10 32 L30 12 H70 V32 Z"/>
        <path class="flap r" d="M130 32 L110 12 H70 V32 Z"/>
        <path class="side" d="M10 32 H130 V110 H10 Z"/>
        <path class="tape" d="M61 12 H79 V52 H61 Z"/>
        <text x="70" y="82"${name.length > 9 ? ' textLength="106" lengthAdjust="spacingAndGlyphs"' : ""}>${name}</text>
      </svg>
    </button>`);
    slips.insertAdjacentHTML("beforeend", `
    <div class="slip" role="tabpanel" id="slip-${i}" aria-labelledby="box-${i}" tabindex="0">
      <h3 class="which">${name}</h3>
      <div><h3>${t("goes-in")}</h3><p>${saved}</p></div>
      <div><h3>${t("back-linux")}</h3><p>${linux}</p></div>
      <div><h3>${t("back-windows")}</h3><p>${windows}</p></div>
    </div>`);
  });
  open(opened);
}

/** Opens one box and closes the others. They behave like tabs. */
function open(index) {
  opened = index;
  [...list.children].forEach((tab, i) => {
    tab.setAttribute("aria-selected", i === index);
    tab.tabIndex = i === index ? 0 : -1;
    slips.children[i].hidden = i !== index;
  });
}
list.addEventListener("click", (e) => {
  const tab = e.target.closest(".box");
  if (tab) open([...list.children].indexOf(tab));
});
// Arrow keys, Home and End move between boxes, as people expect of tabs.
list.addEventListener("keydown", (e) => {
  const tabs = [...list.children];
  const now = tabs.indexOf(document.activeElement);
  const next = { ArrowRight: now + 1, ArrowLeft: now - 1, Home: 0, End: tabs.length - 1 }[e.key];
  if (next === undefined) return;
  e.preventDefault();
  const i = (next + tabs.length) % tabs.length;
  open(i);
  tabs[i].focus();
});

// Every command has a Copy button. Its label says which one, for screen readers.
const commands = [...document.querySelectorAll(".command")].map((command) => ({
  where: command.querySelector(".where"),
  code: command.querySelector("code"),
  copy: command.querySelector("button"),
}));

/** Puts a Copy button back to normal, in the current language. */
function resetCopy({ where, copy }) {
  copy.textContent = t("copy");
  copy.setAttribute("aria-label", `${t("copy")}: ${where.textContent.replace(/^\d\. /, "")}`);
  copy.classList.remove("done");
}
for (const command of commands) {
  const { code, copy } = command;
  copy.setAttribute("aria-live", "polite");
  copy.addEventListener("click", async () => {
    try {
      await navigator.clipboard.writeText(code.textContent);
      copy.textContent = t("copied");
      copy.setAttribute("aria-label", t("copied"));
      copy.classList.add("done");
      setTimeout(() => resetCopy(command), 2000);
    } catch {
      // Clipboard access is blocked: select the text so Ctrl+C works.
      getSelection().selectAllChildren(code);
    }
  });
}

// Nobody installs this on a phone, so phones offer to pass the page on. Where
// sharing is not supported, the address is copied instead.
const send = document.querySelector(".send");
send.addEventListener("click", async () => {
  const url = location.origin + location.pathname;
  try {
    if (navigator.share) {
      await navigator.share({ title: document.title, url });
    } else {
      await navigator.clipboard.writeText(url);
      const label = send.textContent;
      send.textContent = t("copied");
      setTimeout(() => (send.textContent = label), 2000);
    }
  } catch {
    // The person closed the share sheet. Nothing to do.
  }
});

// The cart waits outside the page until somebody scrolls down to it. Without
// this script, or with less motion, it simply stands there.
const scene = document.querySelector(".scene");
if (!matchMedia("(prefers-reduced-motion: reduce)").matches) {
  scene.classList.add("parked");
  const watcher = new IntersectionObserver((entries) => {
    for (const { isIntersecting, target } of entries) {
      if (!isIntersecting) continue;
      watcher.unobserve(target);
      if (target !== scene) target.classList.add("seen");
      // Also when the footer is seen first: End jumps right past the cart.
      scene.classList.replace("parked", "rolling");
    }
  }, { threshold: 0.4 });
  watcher.observe(scene);
  watcher.observe(document.querySelector("footer"));
}

/** Shows the whole page in the chosen language. */
function translate() {
  document.documentElement.lang = language.value;
  for (const { element, html, links } of marked) {
    const text = translations[language.value]?.[element.dataset.t];
    element.innerHTML = text ? markup(text, links) : html;
  }
  drawBoxes();
  commands.forEach(resetCopy);
}

// ?lang=de wins, then the last choice, then the language of the browser.
let saved = null;
try {
  saved = localStorage.getItem("language");
} catch {
  // Storage is blocked. The choice then lasts until the page is closed.
}
const wanted = [new URLSearchParams(location.search).get("lang"), saved, ...navigator.languages];
const known = [...language.options].map((option) => option.value);
language.value = wanted.map((code) => code?.slice(0, 2).toLowerCase()).find((code) => known.includes(code)) ?? "en";
language.addEventListener("change", () => {
  try {
    localStorage.setItem("language", language.value);
  } catch {
    // See above.
  }
  translate();
});
translate();
