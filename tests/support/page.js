// What the page tests (tests/page.rs) find on the page and measure there, as `desk.…` in the
// scripts they run. Every document of the page runs this first. Things are found by their role
// and their name, as a reader of the screen is told them; the names of the finders are those
// of client/src/testing/page.ts. The roles and the names are worked out here as the browser
// does for what this page has (the browser's own, `computedRole`, takes a millisecond an
// element).
window.desk = (() => {
  /** The elements that have a role without saying so. */
  const IMPLICIT = {
    button:
      "button, input[type=button], input[type=submit], input[type=reset], input[type=image]",
    link: "a[href], area[href]",
    textbox:
      "textarea, input:not([type]), input[type=text], input[type=email], input[type=tel], input[type=url]",
    searchbox: "input[type=search]",
    checkbox: "input[type=checkbox]",
    radio: "input[type=radio]",
    slider: "input[type=range]",
    spinbutton: "input[type=number]",
    combobox: "select:not([multiple]):not([size])",
    listbox: "select[multiple], select[size]",
    option: "option",
    list: "ul, ol",
    listitem: "ul > li, ol > li",
    dialog: "dialog",
    group: "fieldset, details, optgroup",
    img: "img:not([alt=''])",
    heading: "h1, h2, h3, h4, h5, h6",
    navigation: "nav",
    main: "main",
    region: "section[aria-label], section[aria-labelledby]",
    status: "output",
    form: "form[aria-label], form[aria-labelledby]",
  };
  /** The role of `element`: the one it says, or the one it has without saying so. */
  function role(element) {
    const said = element.getAttribute("role")?.trim().split(/\s+/)[0];
    if (said) {
      return said;
    }
    return (
      Object.keys(IMPLICIT).find((one) => element.matches(IMPLICIT[one])) ?? ""
    );
  }
  /** Whether `element` is out of what a reader of the screen is told. */
  const hidden = (element) =>
    !element.checkVisibility({ visibilityProperty: true }) ||
    element.closest("[aria-hidden=true]") !== null;
  const flat = (text) => text.replace(/\s+/g, " ").trim();
  /** The roles whose name is what they hold. */
  const FROM_CONTENT = new Set([
    "button",
    "link",
    "tab",
    "menuitem",
    "menuitemradio",
    "menuitemcheckbox",
    "option",
    "radio",
    "checkbox",
    "switch",
    "heading",
    "cell",
    "columnheader",
    "rowheader",
    "tooltip",
    "treeitem",
  ]);
  /** The text `node` gives the name of what holds it. */
  function held(node) {
    if (node.nodeType === Node.TEXT_NODE) {
      return node.textContent;
    }
    if (node.nodeType !== Node.ELEMENT_NODE || hidden(node)) {
      return "";
    }
    const label = node.getAttribute("aria-label")?.trim();
    if (label) {
      return label;
    }
    if (node.matches("img")) {
      return node.getAttribute("alt") ?? "";
    }
    const inline = getComputedStyle(node).display.startsWith("inline");
    const inner = [...node.childNodes].map(held).join("");
    return inline ? inner : ` ${inner} `;
  }
  /** The name of `element`, as a reader of the screen is told it. */
  function name(element) {
    const by = element.getAttribute("aria-labelledby");
    if (by) {
      return flat(
        by
          .split(/\s+/)
          .map((id) => document.getElementById(id))
          .filter(Boolean)
          .map((one) => one.getAttribute("aria-label") ?? held(one))
          .join(" "),
      );
    }
    const label = element.getAttribute("aria-label")?.trim();
    if (label) {
      return flat(label);
    }
    if (element.labels?.length) {
      return flat([...element.labels].map(held).join(" "));
    }
    if (element.matches("fieldset")) {
      const legend = element.querySelector(":scope > legend");
      if (legend) {
        return flat(held(legend));
      }
    }
    if (element.matches("img")) {
      return flat(element.getAttribute("alt") ?? "");
    }
    if (FROM_CONTENT.has(role(element))) {
      const inner = flat([...element.childNodes].map(held).join(""));
      if (inner) {
        return inner;
      }
    }
    return flat(element.getAttribute("title") ?? "");
  }
  const named = (element, wanted) =>
    wanted === undefined ||
    (wanted instanceof RegExp
      ? wanted.test(name(element))
      : name(element) === wanted);
  /** Every element with `role` and `name` (a string, whole, or a RegExp) in `within`, that a reader of the screen is told of. */
  function all(role_, wanted, within) {
    const scope = arguments.length < 3 ? document.body : within;
    if (!scope) {
      return [];
    }
    const may = `[role~="${role_}"]${IMPLICIT[role_] ? `, ${IMPLICIT[role_]}` : ""}`;
    return [scope, ...scope.querySelectorAll(may)].filter(
      (element) =>
        element.matches(may) &&
        role(element) === role_ &&
        !hidden(element) &&
        named(element, wanted),
    );
  }
  /** The one element with `role` and `name` in `within`: null while there is none. */
  function one(role_, wanted, within) {
    const found =
      arguments.length < 3 ? all(role_, wanted) : all(role_, wanted, within);
    if (found.length > 1) {
      throw new Error(`${found.length} elements are ${role_} ${wanted}`);
    }
    return found[0] ?? null;
  }
  const words = (element) => element.textContent.replace(/\s+/g, " ").trim();
  /** The innermost element in `within` whose text is `text`, whole: null while there is none. */
  function text(text, within) {
    const scope = arguments.length < 2 ? document.body : within;
    if (!scope) {
      return null;
    }
    const found = [...scope.querySelectorAll("*")].filter(
      (element) =>
        words(element) === text &&
        ![...element.children].some((child) => words(child) === text),
    );
    return found.find((element) => element.checkVisibility()) ?? null;
  }

  const cards = () => all("listitem", undefined, one("list", "作った動画"));
  const player = () => one("group", "つないだ動画の再生");

  /** The box of `element` in the window, as [x, y, width, height]. */
  function box(element) {
    const { x, y, width, height } = element.getBoundingClientRect();
    return [x, y, width, height];
  }

  /** The colours the test videos are made of, and black. */
  const COLOURS = {
    red: [255, 0, 0],
    yellow: [255, 255, 0],
    lime: [0, 255, 0],
    cyan: [0, 255, 255],
    blue: [0, 0, 255],
    magenta: [255, 0, 255],
    black: [0, 0, 0],
  };
  /** The colour of the test videos, or black, that the colour [r, g, b] is nearest to. */
  function nearest([r, g, b]) {
    const far = ([a, b2, c]) => Math.hypot(r - a, g - b2, b - c);
    return Object.keys(COLOURS).reduce((best, name) =>
      far(COLOURS[name]) < far(COLOURS[best]) ? name : best,
    );
  }
  /** The colour [r, g, b] in the middle of a canvas. */
  function middle(canvas) {
    const [r, g, b] = canvas
      .getContext("2d")
      .getImageData(Math.floor(canvas.width / 2), Math.floor(canvas.height / 2), 1, 1).data;
    return [r, g, b];
  }

  return {
    role,
    name,
    all,
    one,
    text,
    box,
    /** Whether `element` is there (not null or undefined) and shows: it has a box, and is not hidden. */
    shows: (element) =>
      element != null &&
      element.checkVisibility({ visibilityProperty: true }) &&
      element.getBoundingClientRect().width > 0,
    /** How far the page reaches beyond the right side of the window. */
    spill: () => document.documentElement.scrollWidth - window.innerWidth,
    /** How much of `element` lies in the window, from 0 to 1, as the browser sees it: 0 while there is none. */
    inView: (element) =>
      new Promise((done) => {
        if (!element) {
          done(0);
          return;
        }
        const watch = new IntersectionObserver(([seen]) => {
          watch.disconnect();
          done(seen.intersectionRatio);
        });
        watch.observe(element);
      }),
    /**
     * Where the mouse presses `element`, once it is brought into the window: its middle, once
     * it is where it was a frame before and nothing else lies over it there; null while it
     * moves or something does.
     */
    async aim(element) {
      element.scrollIntoViewIfNeeded(true);
      const before = box(element).join();
      await new Promise((done) => requestAnimationFrame(done));
      const [x, y, width, height] = box(element);
      const at = [x + width / 2, y + height / 2];
      return before === [x, y, width, height].join() &&
        element.contains(document.elementFromPoint(...at))
        ? at
        : null;
    },
    /** Writes `text` in the field `element`, as typing it does. */
    fill(element, text) {
      element.focus();
      element.value = text;
      element.dispatchEvent(new InputEvent("input", { bubbles: true }));
    },
    /** Puts the slider `element` at `value`. */
    slide(element, value) {
      element.focus();
      element.value = value;
      element.dispatchEvent(new Event("input", { bubbles: true }));
      element.dispatchEvent(new Event("change", { bubbles: true }));
    },
    /** Chooses the option called `label` of the select `element`. */
    choose(element, label) {
      const option = [...element.options].find((one) => one.label === label);
      element.value = option.value;
      element.dispatchEvent(new Event("input", { bubbles: true }));
      element.dispatchEvent(new Event("change", { bubbles: true }));
    },
    /** The colour a variable of the theme stands for, as a computed style says it. */
    resolved(variable) {
      const probe = document.createElement("i");
      probe.style.color = `var(${variable})`;
      document.body.append(probe);
      const colour = getComputedStyle(probe).color;
      probe.remove();
      return colour;
    },

    // the timeline of a video, and the setting above it
    words: () => one("textbox", "タイムライン"),
    setting: () => one("textbox", "設定"),
    make: () =>
      one(
        "button",
        /(?:ラフ動画を撮る|テイク撮る|KF候補を作る|枚作る|本動画カットを撮る)$/,
        document.querySelector("form") ?? document,
      ),
    /** The checkbox group of the form that names the models. */
    model: () => one("group", "モデル"),
    /** Selects only `label` among the model checkboxes of the form. */
    chooseModel(label) {
      const group = one("group", "モデル");
      if (!group) {
        return false;
      }
      const boxes = all("checkbox", undefined, group);
      const target = boxes.find((box) => name(box) === label);
      if (!target) {
        return false;
      }
      if (!target.checked) {
        target.click();
      }
      for (const other of boxes) {
        if (other !== target && other.checked) {
          other.click();
        }
      }
      return true;
    },
    /** The focused detail stage on the right pane; null while showing the workbench. */
    detail: () => one("region", "仕事の詳細"),
    /** A button of the mobile 3-tab navigation bar (hidden at >= 800px). */
    mobileTab: (label) =>
      one("button", new RegExp(`^${label}`), one("navigation", "画面切り替え")),
    /** Switches back to the creation workbench (desktop stage tab or mobile 作成 tab). */
    toWorkbench() {
      const nav = one("navigation", "画面切り替え");
      if (nav && nav.checkVisibility()) {
        const tab = one("button", /^作成/, nav);
        if (tab && tab.getAttribute("aria-current") !== "page") {
          tab.click();
        }
        return;
      }
      const tab = one("button", "作成窓口");
      if (tab && tab.getAttribute("aria-pressed") !== "true") {
        tab.click();
      }
    },
    /** Switches to the job list on mobile viewports (< 800px). */
    toList() {
      const nav = one("navigation", "画面切り替え");
      if (nav && nav.checkVisibility()) {
        const back = one("button", "一覧へ戻る") ?? one("button", "作成窓口へ戻る");
        if (back && back.checkVisibility()) {
          back.click();
        }
        const tab = one("button", /^作業場/, nav);
        if (tab && tab.getAttribute("aria-current") !== "page") {
          tab.click();
        }
      }
    },
    cards,
    /** What the cards say, in their order: the words each was ordered with. */
    listed: () =>
      cards().map((card) => card.querySelector(".words")?.textContent ?? ""),
    /** The card of the job ordered with `text`. */
    cardOf: (text) =>
      cards().find(
        (card) => card.querySelector(".words")?.textContent === text,
      ) ?? null,
    /** The row of a card: pressed, it selects the job into the detail stage. */
    opener: (card) => card?.querySelector(":scope > .toggle") ?? null,
    /** The grip of the `n`th card (from 0): present only while 並び替え mode is enabled. */
    grip: (n) => one("button", /順番を入れ替える$/, cards()[n]),
    /** The toggle button that enables/disables explicit reorder mode. */
    reorderBtn: () => one("button", "並び替え"),
    slot: (name) => one("group", name),
    /** A tab by its whole name. */
    tab: (name) => one("tab", name),
    dialog: (name) => one("dialog", name),
    menu: () => one("menu"),
    /** Where the videos of the open tab are played one after the other. */
    player,
    /** Where the whole stands, and what moves it. */
    position: () => one("slider", "再生位置", player()),
    /** The mark on the `n`th card (from 0) that plays from its video on. */
    fromMark: (n) => one("button", "この動画から再生する", cards()[n]),
    /** What the page says about the export of the open tab's label. */
    exportRow: () => one("group", "動画の書き出し"),
    /**
     * The colour of the test videos (or black) the middle of the stage shows: what is drawn
     * there on its canvas, where nothing lies over the canvas. Null while something does.
     */
    onStage() {
      const canvas = player()?.querySelector(".stage canvas");
      if (!canvas) {
        return null;
      }
      const [x, y, width, height] = box(canvas);
      if (document.elementFromPoint(x + width / 2, y + height / 2) !== canvas) {
        return null;
      }
      return nearest(middle(canvas));
    },
    nearest,
    /** The colour [r, g, b] of the middle of the picture a video stands on, or of a picture, as the browser decodes it. */
    drawn(source) {
      const canvas = document.createElement("canvas");
      canvas.width = source.videoWidth ?? source.naturalWidth;
      canvas.height = source.videoHeight ?? source.naturalHeight;
      canvas.getContext("2d").drawImage(source, 0, 0);
      return middle(canvas);
    },
    stillWords: () => one("textbox", "どんな絵にするか"),
    /** The pill of take `n` of an open card: what turns the card to it. */
    pill: (card, n) => one("radio", new RegExp(`^テイク ${n}・`), card),
    /** The pill of take `n` as it is pressed: the radio within it lets presses through. */
    pick: (card, n) =>
      one("radio", new RegExp(`^テイク ${n}・`), card)?.closest(".pick") ?? null,
    /** The menu of a take. */
    takeMenu: () => one("menu", /^テイク \d+$/),
    /** The mark of what a card's job makes, a video or a still: its folded row shows it. */
    kindMark: (card) => card?.querySelector(":scope > .kind svg") ?? null,
    /**
     * Where the parts of each card's row lie, in their order: the grip, the small picture and
     * the mark of the kind (null where they are not shown), the row, the end of the row and
     * the words.
     */
    rows: () =>
      cards().map((card) => {
        const part = (selector) => {
          const found = card.querySelector(`:scope > ${selector}`);
          if (!found || !found.checkVisibility()) {
            return null;
          }
          const { x, y, width, height } = found.getBoundingClientRect();
          return { x, y, width, height, right: x + width, middle: y + height / 2 };
        };
        const words = card.querySelector(".words").getBoundingClientRect();
        const whole = card.getBoundingClientRect();
        return {
          text: card.querySelector(".words").textContent,
          height: whole.height,
          left: whole.x,
          rail: part(".rail"),
          thumb: part(".thumb"),
          mark: part(".kind svg"),
          row: part(".toggle"),
          marks: part(".marks"),
          words: { x: words.x, width: words.width },
        };
      }),
    /** Where the list and the stage (workbench / detail / preview) lie. */
    columns() {
      const whole = document.querySelector(".desk");
      const style = getComputedStyle(whole);
      const right = document.querySelector(".desk > .stage");
      const shelf = document.querySelector(".desk > .shelf");
      const place = (element) => {
        if (!element || !element.checkVisibility()) {
          return null;
        }
        const { x, y, width, height } = element.getBoundingClientRect();
        return { x, y, width, height };
      };
      return {
        tracks: style.gridTemplateColumns.split(" ").map((track) => parseFloat(track)),
        gap: parseFloat(style.columnGap),
        padding: [parseFloat(style.paddingLeft), parseFloat(style.paddingRight)],
        desk: place(whole),
        shelf: place(shelf),
        right: place(right),
        window: innerWidth,
      };
    },
    /** Hands the page's input of files a PNG (given in base64) as if it was chosen in the dialog of files. */
    handFile(data, name) {
      const input = document.querySelector('input[type="file"]');
      const bytes = Uint8Array.from(atob(data), (c) => c.charCodeAt(0));
      const files = new DataTransfer();
      files.items.add(new File([bytes], name, { type: "image/png" }));
      input.files = files.files;
      input.dispatchEvent(new Event("change", { bubbles: true }));
    },
  };
})();
