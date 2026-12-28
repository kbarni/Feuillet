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

  // The row of close-ups. It turns by one every few seconds, but not under the pointer, with the focus in it, out of
  // sight, or for a reader who asked for less motion. A dash for each close-up is dark when it is in sight.
  const row = document.querySelector(".closeups");
  if (row) {
    const cards = [...row.children];
    const turner = document.querySelector(".turn");
    const [back, dashes, on, hold] = turner.children;
    dashes.append(...cards.map(() => document.createElement("i")));
    row.tabIndex = 0;
    row.setAttribute("aria-labelledby", "short");
    row.after(turner);
    turner.hidden = false;
    const seen = (i) => dashes.children[i].classList.contains("on");
    const sight = new IntersectionObserver((entries) => {
      for (const entry of entries) dashes.children[cards.indexOf(entry.target)].classList.toggle("on", entry.intersectionRatio > 0.9);
      back.setAttribute("aria-disabled", String(seen(0)));
      on.setAttribute("aria-disabled", String(seen(cards.length - 1)));
    }, { root: row, threshold: [0, 0.91] });
    cards.forEach((card) => sight.observe(card));

    const behavior = calm ? "auto" : "smooth";
    const step = () => cards[1].offsetLeft - cards[0].offsetLeft;
    const turnBy = (count) => row.scrollBy({ left: count * step(), behavior });
    const page = () => Math.max(1, dashes.querySelectorAll(".on").length);

    let wanted = !calm;
    let shown = false;
    let timer;
    const wait = () => {
      clearTimeout(timer);
      hold.textContent = wanted ? hold.dataset.pause : hold.dataset.play;
      if (wanted && shown) timer = setTimeout(turn, 4000);
    };
    const turn = () => {
      const busy = row.matches(":hover, :focus-visible, :focus-within") || document.hidden;
      if (!busy) {
        if (seen(cards.length - 1)) row.scrollTo({ left: 0, behavior });
        else turnBy(1);
      }
      wait();
    };
    new IntersectionObserver(([entry]) => {
      shown = entry.isIntersecting;
      wait();
    }, { threshold: 0.5 }).observe(row);
    back.addEventListener("click", () => { turnBy(-page()); wait(); });
    on.addEventListener("click", () => { turnBy(page()); wait(); });
    hold.addEventListener("click", () => { wanted = !wanted; wait(); });
    // Turned by hand: the wait starts again.
    for (const kind of ["wheel", "touchmove", "keydown"]) row.addEventListener(kind, wait, { passive: true });
  }

  // The page and its Markdown: the links work alone; this keeps the place, and adds the app's shortcut.
  const source = document.getElementById("source");
  if (source) {
    const isSource = () => location.hash === "#source";
    const titles = [...document.querySelectorAll("article :is(h2, h3, h4)[id]")];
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
