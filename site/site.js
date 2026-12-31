// The boxes that open, and the Copy buttons. The page has no other scripts.

// Name, what is saved, how it comes back on Linux, and on Windows.
const boxes = [
  ["Files", "Documents, Desktop, Pictures and Downloads, or any folders you list. Unchanged data is stored only once.", "Into the same folders, even if your Linux calls them Dokumente or Descargas.", "Into the same folders, even if Windows moved them into OneDrive."],
  ["Apps", "Every app winget can reinstall, plus a list of the ones it cannot.", "From Flathub, if the same app is there. The rest becomes a checklist with suggestions.", "winget installs the latest versions. The rest becomes a checklist."],
  ["Wi-Fi", "Your saved networks and their passwords. They are stored only inside the encrypted backup.", "Added to NetworkManager, which most desktops use.", "Added back to Windows, ready to connect."],
  ["Fonts", "Fonts you or your apps added. The ones that come with Windows are skipped.", "Installed for you, in every app.", "Installed and registered."],
  ["Theme", "Wallpaper, accent color, and light or dark mode.", "Applied on GNOME and KDE Plasma. Cinnamon gets the wallpaper.", "Applied right away."],
  ["Defaults", "Which app opens which link and file type.", "As a list of what you used. Linux has its own apps for most of it.", "As a checklist. Windows only lets you change these yourself."],
];

const list = document.querySelector(".boxes");
const slips = document.querySelector(".slips");

// Draw a box and its description for each entry. Style lives in style.css.
boxes.forEach(([name, saved, linux, windows], i) => {
  list.insertAdjacentHTML("beforeend", `
    <button class="box" type="button" role="tab" id="box-${i}" aria-controls="slip-${i}" aria-label="${name}">
      <svg viewBox="0 -34 140 142" aria-hidden="true">
        <path class="dark" d="M10 32 L30 12 H110 L130 32 Z"/>
        <path class="flap l" d="M10 32 L30 12 H70 V32 Z"/>
        <path class="flap r" d="M130 32 L110 12 H70 V32 Z"/>
        <path class="side" d="M10 32 H130 V110 H10 Z"/>
        <path class="tape" d="M61 12 H79 V52 H61 Z"/>
        <text x="70" y="82">${name}</text>
      </svg>
    </button>`);
  slips.insertAdjacentHTML("beforeend", `
    <div class="slip" role="tabpanel" id="slip-${i}" aria-labelledby="box-${i}" tabindex="0">
      <h3 class="which">${name}</h3>
      <div><h3>What goes in</h3><p>${saved}</p></div>
      <div><h3>On Linux</h3><p>${linux}</p></div>
      <div><h3>On a fresh Windows</h3><p>${windows}</p></div>
    </div>`);
});

// They behave like tabs: one is open, and only that one is a tab stop.
const tabs = [...list.children];
/** Opens one box and closes the others. */
function open(index) {
  tabs.forEach((tab, i) => {
    tab.setAttribute("aria-selected", i === index);
    tab.tabIndex = i === index ? 0 : -1;
    slips.children[i].hidden = i !== index;
  });
}
tabs.forEach((tab, i) => tab.addEventListener("click", () => open(i)));
// Arrow keys, Home and End move between boxes, as people expect of tabs.
list.addEventListener("keydown", (e) => {
  const now = tabs.indexOf(document.activeElement);
  const next = { ArrowRight: now + 1, ArrowLeft: now - 1, Home: 0, End: tabs.length - 1 }[e.key];
  if (next === undefined) return;
  e.preventDefault();
  const i = (next + tabs.length) % tabs.length;
  open(i);
  tabs[i].focus();
});
open(0);

// Every command has a Copy button. Its label says which one, for screen readers.
for (const command of document.querySelectorAll(".command")) {
  const code = command.querySelector("code");
  const copy = command.querySelector("button");
  copy.setAttribute("aria-live", "polite");
  const label = `Copy the command for ${command.querySelector(".where").textContent.replace(/^[\d. ]*On /, "")}`;
  copy.setAttribute("aria-label", label);
  copy.addEventListener("click", async () => {
    try {
      await navigator.clipboard.writeText(code.textContent);
      copy.textContent = "Copied";
      copy.setAttribute("aria-label", "Copied");
      copy.classList.add("done");
      setTimeout(() => {
        copy.textContent = "Copy";
        copy.setAttribute("aria-label", label);
        copy.classList.remove("done");
      }, 2000);
    } catch {
      // Clipboard access is blocked: select the text so Ctrl+C works.
      getSelection().selectAllChildren(code);
    }
  });
}
