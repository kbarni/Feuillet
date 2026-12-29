// The theme, the films of the app and the manual's contents. The pages work without it.
(() => {
  const root = document.documentElement;
  const isDark = () => ["dark", "midnight", "cocoa"].includes(root.dataset.theme);
  const swatches = [...document.querySelectorAll("[data-set]")];

  // Films: played while they can be seen, unless the reader asked for less motion or paused them.
  const calm = matchMedia("(prefers-reduced-motion: reduce)").matches;
  const films = [...document.querySelectorAll(".film")].map((figure) => {
    const video = figure.querySelector("video");
    const keys = figure.querySelector(".keys");
    const hold = figure.querySelector(".hold");
    const film = { figure, video, seen: false, wanted: !calm };
    film.update = () => {
      const src = isDark() ? video.dataset.dark : video.dataset.light;
      if (film.seen && film.wanted) {
        if (video.getAttribute("src") !== src) {
          const at = video.currentTime;
          figure.classList.remove("running");
          video.src = src;
          video.currentTime = at;
        }
        video.play().catch(() => {});
      } else {
        video.pause();
        // In the other theme's colours: the still picture is better.
        if (video.getAttribute("src") !== src) figure.classList.remove("running");
      }
      hold.textContent = film.wanted ? hold.dataset.pause : hold.dataset.play;
    };
    hold.hidden = false;
    hold.addEventListener("click", () => {
      film.wanted = !film.wanted;
      film.update();
    });
    video.addEventListener("playing", () => figure.classList.add("running"));

    const track = video.textTracks[0];
    track.mode = "hidden";
    track.addEventListener("cuechange", () => {
      const cue = track.activeCues && track.activeCues[0];
      keys.replaceChildren(...(cue ? cue.text.split(" ") : []).map((key) => {
        const kbd = document.createElement("kbd");
        kbd.textContent = key;
        return kbd;
      }));
    });
    return film;
  });
  const watcher = new IntersectionObserver((entries) => {
    for (const entry of entries) {
      const film = films.find((f) => f.figure === entry.target);
      film.seen = entry.isIntersecting;
      film.update();
    }
  }, { threshold: 0.35 });
  films.forEach((f) => watcher.observe(f.figure));

  // The theme. The button of the bar turns it to its dark or light counterpart.
  const pairs = { light: "dark", sepia: "cocoa", mist: "midnight" };
  const shade = document.querySelector(".shade");
  shade.hidden = false;
  shade.addEventListener("click", () => {
    const now = root.dataset.theme;
    choose(pairs[now] ?? Object.keys(pairs).find((light) => pairs[light] === now));
  });
  const show = (theme) => {
    root.dataset.theme = theme;
    shade.setAttribute("aria-pressed", String(isDark()));
    swatches.forEach((b) => b.setAttribute("aria-pressed", String(b.dataset.set === theme)));
    films.forEach((f) => f.update());
  };
  const choose = (theme) => {
    try { localStorage.setItem("theme", theme); } catch { /* not kept */ }
    show(theme);
  };
  show(root.dataset.theme);
  swatches.forEach((b) => b.addEventListener("click", () => choose(b.dataset.set)));

  // The language menu closes as menus do; its links work without this.
  const languages = document.querySelector(".languages");
  if (languages) {
    addEventListener("click", (e) => { if (!languages.contains(e.target)) languages.open = false; });
    languages.addEventListener("focusout", (e) => {
      if (e.relatedTarget && !languages.contains(e.relatedTarget)) languages.open = false;
    });
    languages.addEventListener("keydown", (e) => {
      if (e.key !== "Escape" || !languages.open) return;
      languages.open = false;
      languages.querySelector("summary").focus();
    });
  }

  // The uses, as slides: a button for each, with its title. Without this they scroll sideways.
  // They turn by themselves, but not under the pointer, with the focus in them, out of sight, once a film is paused,
  // or for a reader who asked for less motion. A film goes on where it was when its slide comes back.
  const uses = document.querySelector(".uses");
  if (uses) {
    const slides = [...uses.children];
    const show = (slide) => {
      const left = slide.offsetLeft - slides[0].offsetLeft;
      uses.scrollTo({ left, behavior: calm ? "auto" : "smooth" });
    };
    const tabs = document.createElement("div");
    tabs.className = "tabs";
    tabs.setAttribute("role", "group");
    tabs.setAttribute("aria-labelledby", "uses");
    tabs.append(...slides.map((slide) => {
      const tab = document.createElement("button");
      tab.type = "button";
      tab.textContent = slide.querySelector("h3").textContent;
      tab.addEventListener("click", () => { show(slide); wait(); });
      return tab;
    }));
    uses.before(tabs);
    uses.tabIndex = 0;
    uses.setAttribute("aria-labelledby", "uses");
    const sight = new IntersectionObserver((entries) => {
      const slide = entries.findLast((entry) => entry.isIntersecting)?.target;
      if (!slide) return;
      [...tabs.children].forEach((tab, i) => {
        if (slides[i] === slide) tab.setAttribute("aria-current", "true");
        else tab.removeAttribute("aria-current");
      });
    }, { root: uses, threshold: 0.6 });
    slides.forEach((slide) => sight.observe(slide));

    let timer;
    let shown = false;
    const wait = () => {
      clearTimeout(timer);
      if (shown && !calm) timer = setTimeout(turn, 8000);
    };
    const turn = () => {
      const busy = [uses, tabs].some((e) => e.matches(":hover, :focus-visible") || e.querySelector(":focus-visible"));
      const paused = films.some((f) => uses.contains(f.figure) && !f.wanted);
      if (!busy && !paused && !document.hidden) {
        const now = [...tabs.children].findIndex((tab) => tab.hasAttribute("aria-current"));
        show(slides[(now + 1) % slides.length]);
      }
      wait();
    };
    new IntersectionObserver(([entry]) => {
      shown = entry.isIntersecting;
      wait();
    }, { threshold: 0.5 }).observe(uses);
    // Left by the pointer, or turned by hand: the wait starts again.
    for (const kind of ["mouseleave", "wheel", "touchmove", "keydown"]) uses.addEventListener(kind, wait, { passive: true });
  }

  // The page and its Markdown: the links work alone; this keeps the place, and adds the app's shortcut.
  const source = document.getElementById("source");
  if (source) {
    const isSource = () => location.hash === "#source";
    const titles = [...document.querySelectorAll("article :is(h2, h3, h4)[id]")].filter((title) => !title.closest(".uses"));
    const lines = [...source.querySelectorAll("code > span")];
    const lineOf = (title) => lines.find((l) => l.textContent.includes(`{#${title.id}`));
    const pairs = titles.map((title) => [title, lineOf(title)]).filter((pair) => pair[1]);
    const turn = () => {
      const [from, to] = isSource() ? [1, 0] : [0, 1];
      const here = pairs.findLast((pair) => pair[from].getBoundingClientRect().top < (isSource() ? 120 : innerHeight * 0.4));
      location.hash = isSource() ? "text" : "source";
      requestAnimationFrame(() => (here ? here[to].scrollIntoView() : scrollTo(0, 0)));
    };
    document.querySelectorAll('a[href="#source"], .to-page').forEach((a) => a.addEventListener("click", (e) => {
      e.preventDefault();
      turn();
    }));
    addEventListener("keydown", (e) => {
      if ((e.ctrlKey || e.metaKey) && !e.altKey && (e.key === "/" || e.key === ":")) {
        e.preventDefault();
        turn();
      }
    });
  }

  // The manual's contents: closed on small screens, and marking the chapter being read.
  const contents = document.querySelector(".contents");
  if (contents) {
    const box = contents.querySelector("details");
    const small = matchMedia("(max-width: 56rem)");
    const fold = () => { box.open = !small.matches; };
    small.addEventListener("change", fold);
    fold();
    const links = [...contents.querySelectorAll("ul ul a")];
    const chapters = links.map((a) => document.getElementById(decodeURIComponent(a.hash.slice(1))));
    let current;
    const mark = () => {
      const last = chapters.findLastIndex((c) => c.getBoundingClientRect().top < innerHeight * 0.3);
      const link = links[Math.max(last, 0)];
      if (link === current) return;
      current?.removeAttribute("aria-current");
      link.setAttribute("aria-current", "true");
      current = link;
      if (!small.matches) {
        const top = link.getBoundingClientRect().top - box.getBoundingClientRect().top;
        if (top < 0 || top > box.clientHeight - 40) box.scrollTop += top - box.clientHeight / 2;
      }
    };
    addEventListener("scroll", mark, { passive: true });
    mark();
    links.forEach((a) => a.addEventListener("click", () => { if (small.matches) box.open = false; }));
  }
})();
