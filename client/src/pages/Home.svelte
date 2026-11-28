<script lang="ts">
  import { tick, untrack } from "svelte";

  import {
    PAGE_VERSION,
    Refused,
    addTake,
    addTakes,
    cancelJob,
    chooseTake,
    deleteJob,
    deleteTake,
    fetchExport,
    fetchInfo,
    fetchJobs,
    fetchPicture,
    forgetExport,
    hearVersion,
    moveJob,
    postOrder,
    putOrder,
    refineTake,
    retake,
    setMilestone,
    settleOn,
    startExport,
    upscaleTake,
    type Export,
    type Info,
    type Job,
    type Kind,
    type Shape,
    type TakeOptions,
  } from "../lib/api";
  import { browser } from "../lib/browser";
  import {
    exportBlock,
    exportLine,
    exportRefusal,
    exportRunning,
    type ExportLine,
  } from "../lib/export";
  import { regain } from "../lib/focus";
  import Icon from "../lib/Icon.svelte";
  import JobDetail from "../lib/JobDetail.svelte";
  import JobList from "../lib/JobList.svelte";
  import { keeper } from "../lib/keep";
  import { labelProblem, zoneLine } from "../lib/labels";
  import Modal from "../lib/Modal.svelte";
  import Picker from "../lib/Picker.svelte";
  import { closesStage, sequence, sources, taken } from "../lib/preview";
  import Preview from "../lib/Preview.svelte";
  import {
    askPreview,
    refreshHold,
    refreshLabels,
    refreshTemplates,
    shelf,
  } from "../lib/shelf.svelte";
  import Slot from "../lib/Slot.svelte";
  import { heard } from "../lib/stale";
  import { refRow, sentAt } from "../lib/steps";
  import Steps from "../lib/Steps.svelte";
  import {
    addsTo,
    forgetting,
    madeAs,
    replaced,
    settling,
    takeFile,
    type Last,
  } from "../lib/takes";
  import TemplateWindow from "../lib/TemplateWindow.svelte";
  import {
    addRefs,
    draftFrom,
    draftModels,
    emptyDraft,
    followFrom,
    formKind,
    formSlot,
    goneAt,
    leftText,
    orderForm,
    placeName,
    refsRoom,
    refusalText,
    sameness,
    scrollToShow,
    slotId,
    stillName,
    unfinished,
    unready,
    untouched,
    usual,
    wanted,
    type Draft,
    type Pick,
    type Pictures,
    type Place,
    type Target,
    type Wanted,
  } from "../lib/view";
  import {
    adjacentJobId,
    allModelsSelected,
    filterJobs,
    nextReviewId,
    normalizeModels,
    QUALITY_PRESETS,
    qualityParams,
    submitLabel,
    toggleAllModels,
    toggleModel,
    viewCounts,
    type ListView,
    type MobilePane,
    type StageMode,
  } from "../lib/workbench";

  const POLL_MS = 1500;
  const RELOADED = "video-desk:reloaded-for";
  const IDLE_EVERY = 4;

  const SHAPES: { value: Shape; label: string }[] = [
    { value: "wide", label: "横" },
    { value: "tall", label: "縦" },
    { value: "square", label: "正方形" },
  ];

  const info = $derived(shelf.info);
  let jobs = $state<Job[] | null>(null);
  let videos = $state<string[]>([]);
  let list = $state<JobList | undefined>();
  const played = $derived(sequence(jobs ?? [], videos));
  const previewing = $derived(shelf.preview === shelf.current && jobs !== null);
  let player = $state<Preview | undefined>();
  let screen = $state<HTMLElement | undefined>();
  let onStage = $state<string | null>(null);
  let shelfBox = $state<HTMLElement | undefined>();
  let stuck = $state(0);

  // Master-detail, triage filter, explicit reorder mode, and mobile pane state.
  let listView = $state<ListView>("all");
  let reordering = $state(false);
  let selectedId = $state<string | null>(null);
  let stageMode = $state<StageMode>("create");
  let mobilePane = $state<MobilePane>("create");

  const counts = $derived(viewCounts(jobs ?? []));
  const visibleJobs = $derived(filterJobs(jobs ?? [], listView));
  const selectedJob = $derived(
    (jobs ?? []).find((one) => one.id === selectedId) ?? null,
  );
  const showingDetail = $derived(
    !previewing && stageMode === "detail" && selectedJob !== null,
  );
  const prevJobId = $derived(adjacentJobId(visibleJobs, selectedId, -1));
  const nextJobId = $derived(adjacentJobId(visibleJobs, selectedId, 1));
  const reviewNextId = $derived(nextReviewId(jobs ?? [], selectedId));
  const canReorder = $derived(listView !== "inbox" && visibleJobs.length >= 2);

  const exportBlocked = $derived.by(() => {
    const label = shelf.labels?.find((label) => label.id === shelf.current);
    return label
      ? exportBlock(info, { ...label, videos: played.length })
      : null;
  });
  const opened = $derived(
    shelf.labels?.find((label) => label.id === shelf.current) ?? null,
  );
  const zoning = $derived(opened ? zoneLine(opened) : null);
  const zoningReason = $derived(
    opened?.depot_mark
      ? opened.depot_mark.failure
      : opened?.depot_rename?.failure,
  );
  let orderProblem = $state<string | null>(null);
  let newer = $state<string | null>(null);
  let failed = $state(false);
  let exported = $state<Export | null>(null);
  let exportProblem = $state<string | null>(null);
  let draft = $state<Draft | null>(null);
  const stills = $derived((info?.image_models.length ?? 0) > 0);
  const still = $derived(stills && draft?.kind === "still");
  const ordering = $derived<Kind>(still ? "still" : "video");
  const offered = $derived(
    (still ? info?.image_models : info?.models)?.map((model) => model.name) ??
      [],
  );
  const checkedModels = $derived(
    draft
      ? normalizeModels(
          draftModels(draft),
          offered,
          still
            ? (info?.default_image_model ?? undefined)
            : info?.default_model,
        )
      : [],
  );
  const allChecked = $derived(allModelsSelected(checkedModels, offered));
  const hasDraftInput = $derived(draft !== null && !untouched(draft));

  let shelved: Draft | null = null;
  let formOf: { id: string; r18: boolean } | null = null;
  let reading = 0;
  let shown = 0;
  let pending = $state(0);
  const sending = $derived(pending > 0);
  let line: Promise<void> = Promise.resolve();
  let last: Last | null = null;
  let problem = $state<string | null>(null);
  let now = $state(Date.now() / 1000);
  let choosing = $state<Target | null>(null);
  let chosenFor: Target | null = null;
  let pickerOpen = $state(false);
  let deleting = $state<Job | null>(null);
  let settlingOn = $state<{ job: Job; n: number } | null>(null);
  let moving = $state<Job | null>(null);
  let moveProblem = $state<string | null>(null);
  const others = $derived(
    (shelf.labels ?? []).filter((label) => label.id !== shelf.current),
  );
  let fileInput = $state<HTMLInputElement | undefined>();
  let words = $state<HTMLTextAreaElement | undefined>();
  let setting = $state<HTMLTextAreaElement | undefined>();
  let stageBox = $state<HTMLElement | undefined>();

  async function load() {
    const mine = ++reading;
    try {
      shelf.info ??= await fetchInfo();
      draft ??= emptyDraft(shelf.info);
      await refreshLabels();
      const label = shelf.current;
      const [list, last] = await Promise.all([
        fetchJobs(label),
        fetchExport(label),
        refreshHold(),
      ]);
      if (
        label === shelf.current &&
        mine > shown &&
        orders.waiting(label) === undefined
      ) {
        shown = mine;
        jobs = list.jobs;
        videos = list.videos;
        exported = last;
        failed = false;
      }
    } catch {
      if (mine > shown) {
        failed = true;
      }
    }
  }

  function outdate() {
    shown = reading;
  }

  // Keep selectedId consistent if a job disappears on another client or after deletion.
  $effect(() => {
    if (jobs !== null && selectedId !== null && selectedJob === null) {
      untrack(() => {
        selectedId = null;
        if (stageMode === "detail") {
          stageMode = "create";
        }
      });
    }
  });

  $effect(() => {
    if (problem !== null) {
      void tick().then(() =>
        document
          .querySelector(".problem")
          ?.scrollIntoView({ block: "nearest" }),
      );
    }
  });

  $effect(() => {
    if (!canReorder && reordering) {
      untrack(() => {
        reordering = false;
      });
    }
  });

  // Preserve form separately across R18 vs non-R18 tabs.
  $effect(() => {
    const id = shelf.current;
    const label = shelf.labels?.find((label) => label.id === id);
    if (!label) {
      return;
    }
    untrack(() => {
      if (info && formOf && formOf.id !== id && formOf.r18 !== label.r18) {
        const model = draft?.model ?? info.default_model;
        const models = draft?.models ?? [model];
        const imageModel = draft?.imageModel ?? info.default_image_model ?? "";
        const imageModels =
          draft?.imageModels ?? (imageModel ? [imageModel] : []);
        const quality = draft?.quality ?? "full";
        [draft, shelved] = [shelved ?? emptyDraft(info), draft];
        draft.model = model;
        draft.models = [...models];
        draft.imageModel = imageModel;
        draft.imageModels = [...imageModels];
        draft.quality = quality;
        problem = null;
      }
      formOf = { id, r18: label.r18 };
    });
  });

  // Reset tab-scoped state when switching labels.
  $effect(() => {
    void shelf.current;
    untrack(() => {
      outdate();
      if (shelf.preview !== shelf.current) {
        leavePreview();
      }
      jobs = null;
      videos = [];
      exported = null;
      exportProblem = null;
      orderProblem = null;
      failed = false;
      selectedId = null;
      stageMode = "create";
      reordering = false;
      listView = "all";
      void load();
    });
  });

  $effect(() => {
    void shelf.current;
    if (stills) {
      untrack(() => void refreshTemplates().catch(() => undefined));
    }
  });

  $effect(() => {
    if (previewing) {
      untrack(() => {
        document
          .querySelectorAll<HTMLVideoElement>("#panel video")
          .forEach((video) => video.pause());
        void tick().then(() => screen?.scrollIntoView({ block: "nearest" }));
      });
    }
  });

  $effect(() => {
    const stage = screen;
    const lane = shelfBox;
    if (!stage || !lane) {
      stuck = 0;
      return;
    }
    const measure = () => {
      stuck = taken(
        stage.getBoundingClientRect(),
        lane.getBoundingClientRect(),
        getComputedStyle(stage).position === "sticky",
      );
    };
    const sized = new ResizeObserver(measure);
    sized.observe(stage);
    window.addEventListener("resize", measure);
    measure();
    return () => {
      sized.disconnect();
      window.removeEventListener("resize", measure);
    };
  });

  $effect(() => {
    if (previewing && played.length === 0) {
      untrack(leavePreview);
    }
  });

  $effect(() => {
    const id = onStage;
    void stuck;
    if (id !== null) {
      untrack(() => keepInSight(id));
    }
  });

  function quiet(): boolean {
    const open = document.querySelector(
      '[role="dialog"], [role="menu"], .held',
    );
    return (
      (!draft || untouched(draft)) && !sending && !previewing && open === null
    );
  }

  function readAnew(version: string) {
    sessionStorage.setItem(RELOADED, version);
    browser.reload();
  }

  $effect(() => {
    hearVersion((version) => {
      const reloaded = sessionStorage.getItem(RELOADED);
      const told = heard(version, PAGE_VERSION, quiet(), reloaded);
      if (told === "reload") {
        readAnew(version);
        return;
      }
      newer = told === "offer" ? version : null;
    });
    return () => hearVersion(null);
  });

  $effect(() => {
    let polls = 0;
    const timer = window.setInterval(() => {
      now = Date.now() / 1000;
      polls += 1;
      if (document.hidden) {
        return;
      }
      const asking = shelf.labels?.some(
        (label) =>
          (label.depot_mark !== null && label.depot_mark.failure === null) ||
          (label.depot_rename !== null && label.depot_rename.failure === null),
      );
      if (
        !jobs ||
        unfinished(jobs) ||
        exportRunning(exported) ||
        asking ||
        polls % IDLE_EVERY === 0
      ) {
        void load();
      }
    }, POLL_MS);
    const seen = () => {
      if (!document.hidden) {
        void load();
      }
    };
    document.addEventListener("visibilitychange", seen);
    return () => {
      window.clearInterval(timer);
      document.removeEventListener("visibilitychange", seen);
    };
  });

  function release(pick: Pick | null | undefined) {
    if (pick?.kind === "file") {
      URL.revokeObjectURL(pick.url);
    }
  }

  function releaseAll(form: Draft) {
    [form.first, form.last, ...form.refs].forEach(release);
    form.steps.forEach((step) => step.refs.forEach(release));
  }

  function refsOf(into: Draft, row = 0): Pick[] {
    if (row === 0) {
      return into.refs;
    }
    while (into.steps.length < row) {
      into.steps.push({ instruction: "", refs: [] });
    }
    return into.steps[row - 1].refs;
  }

  function put(target: Target, pick: Pick | null, into: Draft | null = draft) {
    if (!into) {
      return;
    }
    if (typeof target === "string") {
      release(into[target]);
      into[target] = pick;
      return;
    }
    const refs = refsOf(into, target.row);
    if (pick === null) {
      release(refs[target.ref]);
      refs.splice(target.ref, 1);
    } else if (target.ref < refs.length) {
      release(refs[target.ref]);
      refs[target.ref] = pick;
    } else {
      refs.push(pick);
    }
  }

  function fromFile(file: File): Pick {
    return { kind: "file", file, url: URL.createObjectURL(file) };
  }

  type Got = { file: File; depot: string | null } | "gone";

  function held(got: Got): Pick {
    if (got === "gone") {
      return { kind: "gone" };
    }
    const { file, depot } = got;
    const url = URL.createObjectURL(file);
    return depot
      ? { kind: "file", file, url, depot }
      : { kind: "file", file, url };
  }

  function goneFrom(into: Draft, slot: string | null) {
    const target = goneAt(slot);
    const holds =
      typeof target === "string"
        ? into[target] !== null
        : target !== null &&
          (target.row ?? 0) <= into.steps.length &&
          target.ref < refsOf(into, target.row).length;
    if (target !== null && holds) {
      put(target, { kind: "gone" }, into);
    }
  }

  function addMany(picks: Pick[], row = 0) {
    if (!draft || !info || picks.length === 0) {
      return;
    }
    const most = refsRoom(draft, info, row);
    const { refs, left } = addRefs(refsOf(draft, row), picks, most);
    if (row === 0) {
      draft.refs = refs;
    } else {
      draft.steps[row - 1].refs = refs;
    }
    left.forEach(release);
    problem = left.length > 0 ? leftText(left.length, most) : null;
  }

  function room(target: Target | null): number {
    if (!draft || !info || target === null || typeof target === "string") {
      return 1;
    }
    const row = target.row ?? 0;
    const held = row <= draft.steps.length ? refsOf(draft, row).length : 0;
    return target.ref < held ? 1 : refsRoom(draft, info, row) - held;
  }

  function openFiles() {
    if (fileInput) {
      fileInput.multiple = room(choosing) > 1;
      fileInput.click();
    }
  }

  function choose(target: Target) {
    choosing = target;
    chosenFor = target;
    if (info?.depot) {
      pickerOpen = true;
    } else {
      openFiles();
    }
  }

  function filesInstead(marked: Pick[]) {
    pickerOpen = false;
    if (draft && info && room(choosing) > 1 && typeof choosing === "object") {
      const row = choosing?.row ?? 0;
      addMany(marked, row);
      const held = refsOf(draft, row).length;
      if (held >= refsRoom(draft, info, row)) {
        choosing = null;
        return;
      }
      choosing = { ref: held, row: choosing?.row };
    }
    openFiles();
  }

  function chosen(picks: Pick[]) {
    if (choosing !== null && room(choosing) > 1) {
      addMany(picks, typeof choosing === "object" ? (choosing.row ?? 0) : 0);
    } else if (choosing !== null && picks.length > 0) {
      put(choosing, picks[0]);
    }
    pickerOpen = false;
    choosing = null;
  }

  function pastedInto(marked: Pick[], files: File[]) {
    chosen([...marked, ...files.map(fromFile)]);
  }

  async function onfilechange() {
    chosen(Array.from(fileInput?.files ?? []).map(fromFile));
    if (fileInput) {
      fileInput.value = "";
    }
    await tick();
    regain(slotButton(chosenFor));
  }

  function slotButton(target: Target | null): HTMLElement | null {
    if (target === null || !draft) {
      return null;
    }
    if (typeof target === "object" && target.row !== undefined) {
      const add = document.getElementById(`row-${target.row}-add`);
      const held = refsOf(draft, target.row).length;
      return add && !(add as HTMLButtonElement).disabled
        ? add
        : document.getElementById(`row-${target.row}-ref-${held - 1}`);
    }
    return (
      document
        .getElementById(slotId(target, draft.refs.length))
        ?.querySelector("button") ?? null
    );
  }

  async function change(target: Target, how: () => void) {
    how();
    await tick();
    regain(slotButton(target));
  }

  const clear = (target: Target) => change(target, () => put(target, null));
  const putFile = (target: Target, files: File[]) =>
    change(target, () => put(target, fromFile(files[0])));

  function setModels(next: string[]) {
    if (!draft) {
      return;
    }
    if (still) {
      draft.imageModels = next;
      draft.imageModel = next[0] ?? "";
    } else {
      draft.models = next;
      draft.model = next[0] ?? info?.default_model ?? "";
    }
  }

  function onToggleModel(name: string) {
    setModels(toggleModel(checkedModels, name, offered));
  }

  function onToggleAllModels() {
    setModels(
      toggleAllModels(
        checkedModels,
        offered,
        still ? (info?.default_image_model ?? undefined) : info?.default_model,
      ),
    );
  }

  /** Clears words, seed and pictures from the creation workbench while keeping settings. */
  function clearDraft() {
    if (!draft || !info) {
      return;
    }
    releaseAll(draft);
    draft = {
      ...draft,
      setting: "",
      instruction: "",
      seed: "",
      first: null,
      last: null,
      refs: [],
      steps: [],
    };
    last = null;
    problem = null;
    void tick().then(() => words?.focus());
  }

  function leavePreview() {
    shelf.preview = null;
    onStage = null;
  }

  function closePreview() {
    leavePreview();
    document.getElementById(`tab-${shelf.current}`)?.focus();
  }

  function closeOnEscape(event: KeyboardEvent) {
    const layered =
      list?.sorting() === true ||
      document.querySelector('[aria-modal="true"], .menu') !== null;
    if (!closesStage(event, layered)) {
      return;
    }
    if (previewing) {
      event.preventDefault();
      closePreview();
    } else if (showingDetail && shelf.lastFrames) {
      event.preventDefault();
      shelf.lastFrames = false;
    }
  }

  async function exportPlayed() {
    const label = shelf.current;
    closePreview();
    await begin(label);
    await tick();
    document.querySelector(".export")?.scrollIntoView({ block: "nearest" });
  }

  function keepInSight(id: string) {
    const card = document.getElementById(`job-${id}`);
    if (
      !card ||
      !screen ||
      list?.sorting() ||
      getComputedStyle(screen).position !== "sticky"
    ) {
      return;
    }
    const header = document.querySelector("header")?.getBoundingClientRect();
    const by = scrollToShow(
      card.getBoundingClientRect(),
      (header?.bottom ?? 0) + stuck + 12,
      window.innerHeight - 12,
    );
    if (by !== 0) {
      window.scrollBy(0, by);
    }
  }

  /** Brings the creation workbench into view (leaving detail or preview). */
  async function showForm() {
    leavePreview();
    stageMode = "create";
    mobilePane = "create";
    await tick();
    if (!stageBox || !words) {
      return;
    }
    stageBox.scrollTop = 0;
    const header = document.querySelector("header")?.getBoundingClientRect();
    const top = (header?.bottom ?? 0) + 16;
    const box = () => {
      const timeline = words!.getBoundingClientRect();
      const above = setting?.getBoundingClientRect() ?? timeline;
      return { top: above.top, bottom: timeline.bottom };
    };
    const within = scrollToShow(box(), top, window.innerHeight);
    if (within !== 0 && stageBox.scrollHeight > stageBox.clientHeight) {
      stageBox.scrollTop += within;
    }
    const by = scrollToShow(box(), top, window.innerHeight);
    if (by !== 0) {
      window.scrollBy({ top: by, behavior: "smooth" });
    }
  }

  function selectJob(job: Job) {
    leavePreview();
    selectedId = job.id;
    stageMode = "detail";
    if (mobilePane === "create") {
      mobilePane = listView === "milestones" ? "milestones" : "list";
    }
    void tick().then(() => {
      if (stageBox) {
        stageBox.scrollTop = 0;
      }
    });
  }

  function selectJobById(id: string | null) {
    if (!id) {
      return;
    }
    const found = (jobs ?? []).find((one) => one.id === id);
    if (found) {
      selectJob(found);
    }
  }

  function closeDetail() {
    const id = selectedId;
    stageMode = "create";
    void tick().then(() => {
      const row = id
        ? document
            .getElementById(`job-${id}`)
            ?.querySelector<HTMLElement>(":scope > .toggle")
        : null;
      regain(row ?? words ?? null);
    });
  }

  function switchMobilePane(pane: MobilePane) {
    mobilePane = pane;
    if (pane === "create") {
      leavePreview();
      stageMode = "create";
    } else if (pane === "milestones") {
      listView = "milestones";
      stageMode = "create";
    } else {
      if (listView === "milestones") {
        listView = "all";
      }
      stageMode = "create";
    }
  }

  function switchListView(view: ListView) {
    listView = view;
    if (view === "inbox") {
      reordering = false;
    }
    if (view === "milestones") {
      mobilePane = "milestones";
    } else if (mobilePane === "milestones") {
      mobilePane = "list";
    }
  }

  function use(job: Job, to: Place, pick: Pick) {
    if (!draft) {
      return;
    }
    problem = null;
    if (to === "ref") {
      addMany([pick], draft.kind === "still" ? refRow(draft) : 0);
    } else {
      put(to, pick);
      draft.shape = job.shape;
    }
    void showForm().then(() => {
      if (!document.activeElement || document.activeElement === document.body) {
        words?.focus({ preventScroll: true });
      }
    });
  }

  function useFrame(job: Job, to: Place, file: File) {
    use(job, to, fromFile(file));
  }

  /** 1-tap: send captured video frame to Still workbench as base image. */
  function correctFrame(job: Job, file: File) {
    if (!draft || !stills) {
      return;
    }
    draft.kind = "still";
    use(job, "first", fromFile(file));
    void tick().then(() => words?.focus({ preventScroll: true }));
  }

  async function useStill(job: Job, to: Place, n: number) {
    const side = formOf?.r18;
    const file = await fetchPicture(takeFile(job, n), stillName(job.id, n));
    const pick: Pick = file ? fromFile(file) : { kind: "gone" };
    if (formOf?.r18 === side) {
      use(job, to, pick);
      return;
    }
    const into = shelved;
    if (!into || !info) {
      release(pick);
    } else if (to === "ref") {
      const row = into.kind === "still" ? refRow(into) : 0;
      const most = refsRoom(into, info, row);
      const { refs, left } = addRefs(refsOf(into, row), [pick], most);
      if (row === 0) {
        into.refs = refs;
      } else {
        into.steps[row - 1].refs = refs;
      }
      left.forEach(release);
    } else {
      put(to, pick, into);
      into.shape = job.shape;
    }
  }

  /** 1-tap: load finished still into a chosen target kind & slot (e.g. still->video first/last or next still step). */
  async function useStillAs(job: Job, kind: Kind, to: Place, n: number) {
    if (!draft) {
      return;
    }
    const file = await fetchPicture(takeFile(job, n), stillName(job.id, n));
    const pick: Pick = file ? fromFile(file) : { kind: "gone" };
    draft.kind = info ? formKind(kind, info) : kind;
    use(job, to, pick);
    void tick().then(() => words?.focus({ preventScroll: true }));
  }

  interface Press {
    draft: Draft;
    form: FormData;
    order: string;
    seed: string;
    models: string[];
    options: TakeOptions;
  }

  function order(ordered: Draft) {
    problem = info ? unready(ordered, info) : null;
    if (problem !== null) {
      return;
    }
    const label = shelf.current;
    const options =
      ordered.kind === "video"
        ? qualityParams(ordered.quality ?? "full", info)
        : {};
    const press: Press = {
      draft: ordered,
      form: orderForm(ordered, label, info),
      order: sameness(ordered, label),
      seed: ordered.seed.trim(),
      models: draftModels(ordered),
      options,
    };
    pending += 1;
    line = line.then(() => place(press)).finally(() => (pending -= 1));
  }

  async function place(press: Press) {
    try {
      const to = addsTo(last, press.order, jobs);
      const seeded = press.seed === "" || /^\d+$/.test(press.seed);
      const hasOpts =
        press.options.steps !== undefined ||
        press.options.megapixels !== undefined;
      const opts = hasOpts ? press.options : undefined;
      let job: Job | null = null;
      if (to !== null && seeded) {
        const ask =
          press.models.length > 1 && press.seed === ""
            ? addTakes(to, press.models, opts)
            : press.models.length <= 1
              ? addTake(
                  to,
                  press.seed || undefined,
                  press.models[0] || undefined,
                  opts,
                )
              : null;
        if (ask !== null) {
          job = await ask.catch((error: unknown) => {
            if (error instanceof Refused && error.error === "not_found") {
              return null;
            }
            throw error;
          });
        }
      }
      const added = job !== null;
      job ??= await postOrder(press.form);
      last = { id: job.id, order: press.order };
      void showJob(job, added);
    } catch (error) {
      const slot = !(error instanceof Refused)
        ? null
        : press.draft.kind === "still"
          ? formSlot(error.slot, sentAt(press.draft))
          : error.slot;
      if (error instanceof Refused && error.error === "picture_gone") {
        goneFrom(press.draft, slot);
      }
      problem =
        error instanceof Refused
          ? refusalText(error.error, slot, error.message, press.draft.kind)
          : "送れませんでした。もう一度試してください";
    }
  }

  async function showJob(job: Job, known: boolean) {
    if (job.label !== shelf.current) {
      return;
    }
    outdate();
    if (!known && listView !== "all") {
      listView = "all";
    }
    const listed = jobs ?? [];
    jobs = known ? replaced(listed, job) : [...listed, job];
    await tick();
    document
      .getElementById(`job-${job.id}`)
      ?.scrollIntoView({ block: "nearest", behavior: "smooth" });
  }

  const remaking = new Set<string>();

  async function makeAgain(job: Job, n: number) {
    const key = `${job.id} ${n}`;
    if (remaking.has(key)) {
      return;
    }
    remaking.add(key);
    try {
      const fresh = await retake(job.id, n);
      if (fresh.label === shelf.current) {
        outdate();
        jobs = replaced(jobs ?? [], fresh);
      }
    } catch {
      outdate();
      await load();
    } finally {
      remaking.delete(key);
    }
  }

  function ordered(job: Job) {
    if (job.label === shelf.current) {
      outdate();
      jobs = [...(jobs ?? []), job];
    }
  }

  function again(job: Job, model: string | null) {
    return added(addTake(job.id, undefined, model ?? undefined));
  }

  function makeWith(job: Job, models: string[]) {
    return added(
      models.length === 1
        ? addTake(job.id, undefined, models[0])
        : addTakes(job.id, models),
    );
  }

  function refine(job: Job, n: number) {
    return added(refineTake(job.id, n));
  }

  function upscale(job: Job, n: number) {
    return added(upscaleTake(job.id, n));
  }

  async function toggleJobMilestone(job: Job, next: boolean, chosen?: number) {
    try {
      const fresh = await setMilestone(job.id, next, chosen);
      if (fresh.label === shelf.current) {
        outdate();
        jobs = replaced(jobs ?? [], fresh);
        // Recompute export video list (milestone videos supersede non-milestone ones)
        void load();
      }
    } catch {
      outdate();
      await load();
    }
  }

  async function added(asked: Promise<Job>) {
    try {
      const fresh = await asked;
      if (fresh.label === shelf.current) {
        outdate();
        jobs = replaced(jobs ?? [], fresh);
      }
    } catch {
      outdate();
      await load();
    }
  }

  function submit() {
    if (draft) {
      order(draft);
    }
  }

  function onsubmit(event: SubmitEvent) {
    event.preventDefault();
    submit();
  }

  function onkeydown(event: KeyboardEvent) {
    if (event.key === "Enter" && (event.ctrlKey || event.metaKey)) {
      event.preventDefault();
      submit();
    }
  }

  let editing = 0;

  async function copyOf(want: Wanted): Promise<Got> {
    const file = await fetchPicture(want.url, want.name);
    return file ? { file, depot: want.depot } : "gone";
  }

  async function copiesOf(job: Job): Promise<Pictures<Got>> {
    const wants = wanted(job);
    const [first, last, refs, steps] = await Promise.all([
      wants.first && copyOf(wants.first),
      wants.last && copyOf(wants.last),
      Promise.all(wants.refs.map(copyOf)),
      Promise.all(
        (wants.steps ?? []).map((refs) => Promise.all(refs.map(copyOf))),
      ),
    ]);
    return { first, last, refs, steps };
  }

  function fillIn(
    next: Draft,
    mine: number,
    side: boolean | undefined,
    again: Job | null,
  ) {
    if (mine !== editing) {
      releaseAll(next);
      return;
    }
    if (formOf?.r18 === side) {
      putBack(next, again);
      return;
    }
    if (shelved) {
      releaseAll(shelved);
    }
    next.kind = info ? formKind(next.kind, info) : next.kind;
    shelved = next;
  }

  async function edit(job: Job) {
    if (!info || !draft) {
      return;
    }
    const mine = ++editing;
    const side = formOf?.r18;
    const next = draftFrom(job, info, draft.model, draft.imageModel);
    const got = await copiesOf(job);
    const slot = (one: Got | null) => (one === null ? null : held(one));
    fillIn(
      {
        ...next,
        first: slot(got.first),
        last: slot(got.last),
        refs: got.refs.map(held),
        steps: next.steps.map((step, k) => ({
          ...step,
          refs: (got.steps?.[k] ?? []).map(held),
        })),
      },
      mine,
      side,
      job,
    );
  }

  async function follow(job: Job, frame: File) {
    if (!info || !draft) {
      return;
    }
    const mine = ++editing;
    const side = formOf?.r18;
    const next = followFrom(job, info, draft.model, draft.imageModel);
    const refs = await Promise.all(wanted(job).refs.map(copyOf));
    fillIn(
      { ...next, first: fromFile(frame), refs: refs.map(held) },
      mine,
      side,
      null,
    );
  }

  function putBack(next: Draft, again: Job | null) {
    if (draft) {
      releaseAll(draft);
    }
    next.kind = info ? formKind(next.kind, info) : next.kind;
    draft = next;
    last =
      again && madeAs(again, next)
        ? { id: again.id, order: sameness(next, shelf.current) }
        : null;
    problem = null;
    void showForm().then(() => words?.focus({ preventScroll: true }));
  }

  const orders = keeper<{ ids: string[]; moved: string }>(
    (label, order) => putOrder(label, order.ids),
    async (label, order, kept) => {
      if (!kept) {
        orderProblem = "順番を保存できませんでした。もう一度入れ替えてください";
      }
      if (label !== shelf.current) {
        return;
      }
      outdate();
      await load();
      if (!kept) {
        await tick();
        list?.grasp(order.moved);
      }
    },
  );

  /** Merges a reordered subset (e.g. milestones) back into the full label order. */
  function arrange(subsetIds: string[], moved: string) {
    const all = jobs ?? [];
    let fullIds: string[];
    if (subsetIds.length === all.length) {
      fullIds = subsetIds;
    } else {
      const subsetSet = new Set(subsetIds);
      let k = 0;
      fullIds = all.map((job) =>
        subsetSet.has(job.id) ? subsetIds[k++] : job.id,
      );
    }
    const known = new Map(all.map((job) => [job.id, job]));
    outdate();
    jobs = fullIds.flatMap((id) => known.get(id) ?? []);
    videos = fullIds.filter((id) => videos.includes(id));
    orderProblem = null;
    orders.put(shelf.current, { ids: fullIds, moved });
  }

  async function cancel(job: Job) {
    await cancelJob(job.id).catch(() => undefined);
    outdate();
    await load();
  }

  function askDelete(job: Job) {
    deleting = job;
  }

  function keep() {
    deleting = null;
  }

  function inPlaceOf(id: string, at: number): HTMLElement | null {
    const detail = document.querySelector<HTMLElement>(
      `.detail[data-job="${id}"]`,
    );
    const card = document.getElementById(`job-${id}`);
    return (
      detail?.querySelector<HTMLElement>(".takes input:checked") ??
      card?.querySelector<HTMLElement>(":scope > .toggle") ??
      besides(id, at)
    );
  }

  function besides(id: string, at: number): HTMLElement | null {
    const rows = Array.from(
      document.querySelectorAll<HTMLElement>("#panel .jobs > li > .toggle"),
    ).filter((row) => row.parentElement?.id !== `job-${id}`);
    return rows[Math.min(at, rows.length - 1)] ?? words ?? null;
  }

  async function remove(job: Job, asked = true) {
    deleting = null;
    const at = (jobs ?? []).findIndex((one) => one.id === job.id);
    const card = document.getElementById(`job-${job.id}`);
    const inDetail = selectedId === job.id && showingDetail;
    const from =
      asked || inDetail || (card?.contains(document.activeElement) ?? false);
    if (selectedId === job.id) {
      selectedId = null;
      stageMode = "create";
    }
    await deleteJob(job.id).catch(() => undefined);
    outdate();
    await load();
    await tick();
    const next = besides(job.id, at);
    if (from) {
      next?.focus();
    } else {
      regain(next);
    }
  }

  async function forgetTake(job: Job, n: number) {
    const at = (jobs ?? []).findIndex((one) => one.id === job.id);
    await deleteTake(job.id, n).catch(() => undefined);
    outdate();
    await load();
    await tick();
    regain(inPlaceOf(job.id, at));
  }

  function askSettle(job: Job, n: number) {
    settlingOn = { job, n };
  }

  function keepTakes() {
    settlingOn = null;
  }

  async function settle(job: Job, n: number) {
    settlingOn = null;
    const at = (jobs ?? []).findIndex((one) => one.id === job.id);
    await settleOn(job.id, n).catch(() => undefined);
    outdate();
    await load();
    await tick();
    regain(inPlaceOf(job.id, at));
  }

  const adopted = new Map<string, Job>();
  const choices = keeper<number>(
    async (id, n) => {
      adopted.set(id, await chooseTake(id, n));
    },
    async (id, _n, kept) => {
      const fresh = adopted.get(id);
      adopted.delete(id);
      outdate();
      if (kept && fresh) {
        if (fresh.label === shelf.current) {
          jobs = replaced(jobs ?? [], fresh);
        }
      } else {
        await load();
      }
    },
  );

  function useTake(job: Job, n: number) {
    choices.put(job.id, n);
  }

  function askWhere(job: Job) {
    moveProblem = null;
    moving = job;
  }

  function closeMove() {
    moving = null;
  }

  async function move(job: Job, label: string) {
    try {
      await moveJob(job.id, label);
    } catch (error) {
      moveProblem =
        error instanceof Refused
          ? labelProblem(error.error, error.message)
          : "移せませんでした。もう一度試してください";
      await load();
      return;
    }
    const at = (jobs ?? []).findIndex((other) => other.id === job.id);
    moving = null;
    if (selectedId === job.id) {
      selectedId = null;
      stageMode = "create";
    }
    outdate();
    jobs = (jobs ?? []).filter((other) => other.id !== job.id);
    await tick();
    regain(inPlaceOf(job.id, at));
    await load();
  }

  async function begin(label: string) {
    exportProblem = null;
    try {
      const started = await startExport(label);
      if (label === shelf.current) {
        outdate();
        exported = started;
        void load();
      }
    } catch (error) {
      if (error instanceof Refused && error.error === "export_running") {
        await load();
      } else if (label === shelf.current) {
        exportProblem =
          error instanceof Refused
            ? `書き出しを始められませんでした（${exportRefusal(error.error, error.message)}）`
            : "書き出しを始められませんでした。もう一度試してください";
      }
    }
  }

  async function putAway() {
    if (exportProblem !== null) {
      exportProblem = null;
      return;
    }
    await forgetExport(shelf.current).catch(() => undefined);
    outdate();
    exported = null;
    await load();
    await tick();
    regain(besides("", 0));
  }

  const exportShown = $derived.by(
    (): { line: ExportLine; reason: string | null } | null => {
      if (exportProblem !== null) {
        return { line: { text: exportProblem, tone: "danger" }, reason: null };
      }
      return exported
        ? {
            line: exportLine(exported),
            reason: exported.failure?.message ?? null,
          }
        : null;
    },
  );

  const refHint = $derived(
    still
      ? "人物や物の見た目を伝えます。言葉では「2 枚目の絵」のように指せます"
      : "人物や場所の見た目を伝えます。動画のコマにはなりません",
  );

  function pickerTitle(target: Target | null): string {
    const place = typeof target === "string" ? target : "ref";
    return `${placeName(place, ordering)}を選ぶ`;
  }
</script>

<svelte:window onkeydown={closeOnEscape} />

{#snippet unread()}
  {#if failed}
    <div class="state-wrap">
      <p class="state error">読み込みに失敗しました</p>
      <button class="btn" type="button" onclick={() => void load()}>
        再試行
      </button>
    </div>
  {:else}
    <p class="state">
      <span class="spinner" aria-hidden="true"></span>読み込み中…
    </p>
  {/if}
{/snippet}

<!-- Mobile-only sticky 3-tab navigation (hidden at >= 800px via CSS or during preview) -->
{#if draft && info && !previewing}
  <nav class="mobile-nav" aria-label="画面切り替え">
    <button
      class="mobile-tab"
      type="button"
      aria-current={mobilePane === "create" ? "page" : undefined}
      onclick={() => switchMobilePane("create")}
    >
      作成
    </button>
    <button
      class="mobile-tab"
      type="button"
      aria-current={mobilePane === "list" ? "page" : undefined}
      onclick={() => switchMobilePane("list")}
    >
      <span>一覧</span>
      {#if counts.inbox > 0}
        <span class="nav-count">{counts.inbox}</span>
      {/if}
    </button>
    <button
      class="mobile-tab"
      type="button"
      aria-current={mobilePane === "milestones" ? "page" : undefined}
      onclick={() => switchMobilePane("milestones")}
    >
      <span>マイルストーン</span>
      {#if counts.milestones > 0}
        <span class="nav-count">{counts.milestones}</span>
      {/if}
    </button>
  </nav>
{/if}

<div
  class="content desk"
  class:previewing
  class:in-detail={showingDetail}
  data-mobile={mobilePane}
  style:--stuck={`${stuck}px`}
  id="panel"
  role="tabpanel"
  aria-labelledby={`tab-${shelf.current}`}
  data-state={jobs && draft ? "success" : failed ? "error" : "loading"}
>
  {#if !draft || !info}
    {@render unread()}
  {:else}
    <div class="stage" bind:this={stageBox}>
      {#if previewing}
        <div class="screen" bind:this={screen}>
          <Preview
            bind:this={player}
            bind:current={onStage}
            videos={played}
            sources={sources(jobs ?? [])}
            blocked={exportBlocked}
            onexport={() => void exportPlayed()}
            onclose={closePreview}
          />
        </div>
      {:else}
        {#if selectedJob}
          <div class="stage-tabs" role="group" aria-label="作業エリア">
            <button
              class="stage-tab"
              type="button"
              aria-pressed={stageMode === "create"}
              onclick={() => (stageMode = "create")}
            >
              作成窓口
            </button>
            <button
              class="stage-tab"
              type="button"
              aria-pressed={stageMode === "detail"}
              onclick={() => (stageMode = "detail")}
            >
              選別・詳細
            </button>
          </div>
        {/if}

        {#if showingDetail && selectedJob}
          <JobDetail
            job={selectedJob}
            {info}
            {now}
            fps={info.fps}
            usual={(made) => usual(jobs ?? [], selectedJob, made)}
            {ordering}
            hasPrev={prevJobId !== null}
            hasNext={nextJobId !== null}
            hasNextReview={reviewNextId !== null}
            onprev={() => selectJobById(prevJobId)}
            onnext={() => selectJobById(nextJobId)}
            onnextreview={() => selectJobById(reviewNextId)}
            onclose={closeDetail}
            onframe={(to, file) => useFrame(selectedJob, to, file)}
            oncorrect={(file) => correctFrame(selectedJob, file)}
            onuse={(to, n) => void useStill(selectedJob, to, n)}
            onuseas={(kind, to, n) => void useStillAs(selectedJob, kind, to, n)}
            onagain={(model) => void again(selectedJob, model)}
            onwith={(models) => void makeWith(selectedJob, models)}
            onrefine={(n) => void refine(selectedJob, n)}
            onupscale={(n) => void upscale(selectedJob, n)}
            onmilestone={(next, chosen) =>
              void toggleJobMilestone(selectedJob, next, chosen)}
            onedit={() => void edit(selectedJob)}
            oncancel={() => void cancel(selectedJob)}
            ondelete={() => askDelete(selectedJob)}
            ondiscard={() => void remove(selectedJob, false)}
            onforget={(n) => void forgetTake(selectedJob, n)}
            onsettle={(n) => askSettle(selectedJob, n)}
            onchoose={(n) => useTake(selectedJob, n)}
            onretake={(n) => void makeAgain(selectedJob, n)}
            onmove={() => askWhere(selectedJob)}
            onfollow={(file) => void follow(selectedJob, file)}
            onordered={ordered}
          />
        {/if}

        <form class="order" hidden={showingDetail} {onsubmit}>
          {#snippet slotsOf(draft: Draft, info: Info)}
            <div class="slots">
              <Slot
                id={slotId("first", draft.refs.length)}
                label={placeName("first", ordering)}
                hint={still
                  ? "この絵を直します。無ければ、言葉だけから絵を作ります"
                  : "動画の最初のコマになります"}
                pick={draft.first}
                onchoose={() => choose("first")}
                onfiles={(files) => void putFile("first", files)}
                onclear={() => void clear("first")}
              />
              {#if !still}
                <Slot
                  id={slotId("last", draft.refs.length)}
                  label={placeName("last", ordering)}
                  hint="動画の最後のコマになります"
                  pick={draft.last}
                  onchoose={() => choose("last")}
                  onfiles={(files) => void putFile("last", files)}
                  onclear={() => void clear("last")}
                />
              {/if}
              {#each still ? [] : draft.refs as pick, n (n)}
                <Slot
                  id={slotId({ ref: n }, draft.refs.length)}
                  label={draft.refs.length > 1 ? `設定画 ${n + 1}` : "設定画"}
                  hint={refHint}
                  {pick}
                  onchoose={() => choose({ ref: n })}
                  onfiles={(files) => void putFile({ ref: n }, files)}
                  onclear={() => void clear({ ref: n })}
                />
              {/each}
              {#if !still && draft.refs.length < refsRoom(draft, info)}
                <Slot
                  id={slotId({ ref: draft.refs.length }, draft.refs.length)}
                  label="設定画"
                  hint={refHint}
                  pick={null}
                  onchoose={() => choose({ ref: draft?.refs.length ?? 0 })}
                  onfiles={(files) =>
                    void change({ ref: draft?.refs.length ?? 0 }, () =>
                      addMany(files.map(fromFile)),
                    )}
                  onclear={() => undefined}
                  many
                />
              {/if}
            </div>
          {/snippet}

          <div class="order-top">
            {#if stills}
              <fieldset class="kind">
                <legend>作る物</legend>
                {#each [["video", "動画"], ["still", "静止画"]] as [value, name] (value)}
                  <label>
                    <input
                      type="radio"
                      name="kind"
                      {value}
                      bind:group={draft.kind}
                      onchange={() => (problem = null)}
                    />
                    <span>{name}</span>
                  </label>
                {/each}
              </fieldset>
            {/if}
            {#if hasDraftInput}
              <button class="btn clear-btn" type="button" onclick={clearDraft}>
                クリア
              </button>
            {/if}
          </div>

          {@render slotsOf(draft, info)}

          {#if problem}
            <p class="problem" role="alert">{problem}</p>
          {/if}

          {#if still}
            <Steps
              bind:draft
              {info}
              bind:first={words}
              onchoose={(row) =>
                choose({ ref: refsOf(draft!, row).length, row })}
              onfiles={(row, files) =>
                void change({ ref: 0, row }, () =>
                  addMany(files.map(fromFile), row),
                )}
              onclear={(row, n) => put({ ref: n, row }, null)}
              {onkeydown}
            />
          {:else}
            <textarea
              bind:this={setting}
              bind:value={draft.setting}
              rows="2"
              aria-label="設定"
              placeholder="設定：場所・見た目・カメラなど（省略可）"
              {onkeydown}></textarea>
            <textarea
              bind:this={words}
              bind:value={draft.instruction}
              rows="3"
              aria-label="タイムライン"
              placeholder="タイムライン：起きる事を順に（動き・セリフ。日本語で書けます）"
              {onkeydown}></textarea>
          {/if}

          <div class="options">
            {#if !still}
              <fieldset>
                <legend>長さ</legend>
                {#each info.seconds as seconds (seconds)}
                  <label>
                    <input
                      type="radio"
                      name="seconds"
                      value={seconds}
                      bind:group={draft.seconds}
                    />
                    <span>{seconds} 秒</span>
                  </label>
                {/each}
              </fieldset>
            {/if}
            {#if !(still && draft.first)}
              <fieldset>
                <legend>向き</legend>
                {#each SHAPES as shape (shape.value)}
                  <label>
                    <input
                      type="radio"
                      name="shape"
                      value={shape.value}
                      bind:group={draft.shape}
                    />
                    <span>{shape.label}</span>
                  </label>
                {/each}
              </fieldset>
            {/if}
            {#if !still}
              <fieldset class="quality">
                <legend>品質</legend>
                {#each QUALITY_PRESETS as preset (preset.value)}
                  <label title={preset.hint}>
                    <input
                      type="radio"
                      name="quality"
                      value={preset.value}
                      bind:group={draft.quality}
                    />
                    <span>{preset.label}</span>
                  </label>
                {/each}
              </fieldset>
            {/if}
          </div>

          <div class="submit-row">
            {#if offered.length > 1}
              <fieldset class="models">
                <legend>モデル</legend>
                {#each offered as name (name)}
                  <label>
                    <input
                      type="checkbox"
                      checked={checkedModels.includes(name)}
                      onchange={() => onToggleModel(name)}
                    />
                    <span>{name}</span>
                  </label>
                {/each}
                <button
                  class="all-models"
                  type="button"
                  aria-pressed={allChecked}
                  onclick={onToggleAllModels}
                >
                  すべて
                </button>
              </fieldset>
            {/if}
            <div class="go">
              <button class="btn primary" type="submit">
                {submitLabel(checkedModels.length)}
              </button>
            </div>
          </div>

          <details class="more">
            <summary>詳しい設定</summary>
            <label class="seed">
              seed
              <input
                type="text"
                inputmode="numeric"
                pattern="[0-9]*"
                placeholder="毎回変える"
                bind:value={draft.seed}
              />
            </label>
          </details>
        </form>
      {/if}
    </div>

    <input
      class="file"
      type="file"
      accept="image/png,image/jpeg,image/webp"
      aria-label="絵のファイル"
      tabindex="-1"
      bind:this={fileInput}
      onchange={onfilechange}
    />

    <div class="shelf" bind:this={shelfBox}>
      {#if newer}
        {@const version = newer}
        <div class="newer">
          <p role="status">新しい版になりました</p>
          <button class="btn" type="button" onclick={() => readAnew(version)}>
            読み込み直す
          </button>
        </div>
      {/if}
      {#if !jobs}
        {@render unread()}
      {:else}
        {#if failed}
          <p class="stale" role="status">最新の状態を読み込めていません</p>
        {/if}

        {#if jobs.length > 0}
          <div class="shelf-bar">
            <div class="filters" role="group" aria-label="絞り込み">
              <button
                class="filter-btn"
                type="button"
                aria-pressed={listView === "all"}
                onclick={() => switchListView("all")}
              >
                <span>すべて</span>
                <span class="filter-count">{counts.all}</span>
              </button>
              <button
                class="filter-btn"
                type="button"
                aria-pressed={listView === "inbox"}
                onclick={() => switchListView("inbox")}
              >
                <span>選別待ち</span>
                {#if counts.inbox > 0}
                  <span class="filter-count accent">{counts.inbox}</span>
                {:else}
                  <span class="filter-count">0</span>
                {/if}
              </button>
              <button
                class="filter-btn"
                type="button"
                aria-pressed={listView === "milestones"}
                onclick={() => switchListView("milestones")}
              >
                <Icon name="star-filled" />
                <span>マイルストーン</span>
                <span class="filter-count">{counts.milestones}</span>
              </button>
            </div>
            <div class="shelf-tools">
              {#if played.length > 0 && !previewing}
                <button
                  class="icon-btn"
                  type="button"
                  aria-label="つないで再生"
                  title="つないで再生"
                  onclick={() => askPreview(shelf.current)}
                >
                  <Icon name="play" />
                </button>
              {/if}
              <button
                class="icon-btn reorder-btn"
                type="button"
                aria-label="並び替え"
                title={canReorder
                  ? reordering
                    ? "並び替えを終わる"
                    : "順番を並び替える"
                  : "順番を並び替える（2 本以上で有効）"}
                aria-pressed={reordering}
                disabled={!canReorder}
                onclick={() => (reordering = !reordering)}
              >
                <Icon name="arrow-up-down" />
              </button>
            </div>
          </div>
        {/if}

        {#if zoning}
          <div class="zoning" role="group" aria-label="depot のラベル">
            <p class="export-line" class:danger={zoning.tone === "danger"}>
              {#if zoning.tone === "busy"}
                <span class="spinner" aria-hidden="true"></span>
              {:else}
                <Icon name="alert-triangle" />
              {/if}
              <span role="status">{zoning.text}</span>
            </p>
            {#if zoningReason}
              <details>
                <summary>詳しく</summary>
                <p class="reason">{zoningReason}</p>
              </details>
            {/if}
          </div>
        {/if}

        {#if exportShown}
          {@const { line, reason } = exportShown}
          <div class="export" role="group" aria-label="depot への書き出し">
            <p class="export-line" class:danger={line.tone === "danger"}>
              {#if line.tone === "busy"}
                <span class="spinner" aria-hidden="true"></span>
              {:else if line.tone === "danger"}
                <Icon name="alert-triangle" />
              {/if}
              <span role="status">{line.text}</span>
              {#if line.tone === "done" && exported?.page}
                <a href={exported.page} target="_blank" rel="noreferrer">
                  depot で見る
                </a>
              {/if}
            </p>
            {#if line.tone !== "busy"}
              <span class="export-actions">
                {#if line.tone === "danger"}
                  <button
                    class="icon-btn"
                    type="button"
                    aria-label="もう一度書き出す"
                    title="もう一度書き出す"
                    onclick={() => void begin(shelf.current)}
                  >
                    <Icon name="refresh-cw" />
                  </button>
                {/if}
                <button
                  class="icon-btn"
                  type="button"
                  aria-label="閉じる"
                  title="閉じる"
                  onclick={() => void putAway()}
                >
                  <Icon name="x" />
                </button>
              </span>
            {/if}
            {#if reason}
              <details>
                <summary>詳しく</summary>
                <p class="reason">{reason}</p>
              </details>
            {/if}
          </div>
        {/if}

        {#if orderProblem}
          <p class="problem list-problem" role="alert">{orderProblem}</p>
        {/if}

        {#if visibleJobs.length > 0}
          <JobList
            bind:this={list}
            jobs={visibleJobs}
            allJobs={jobs}
            {videos}
            {now}
            {reordering}
            selectedId={showingDetail ? selectedId : null}
            playing={previewing ? onStage : null}
            onselect={selectJob}
            onfrom={previewing ? (job) => player?.from(job.id) : undefined}
            onarrange={arrange}
            ondiscard={(job) => void remove(job, false)}
          />
        {:else if jobs.length > 0}
          <p class="empty-filter">
            {listView === "inbox"
              ? "選別待ちはありません"
              : "マイルストーンはまだありません"}
          </p>
        {/if}
      {/if}
    </div>
  {/if}
</div>

{#if pickerOpen}
  <Picker
    title={pickerTitle(choosing)}
    room={room(choosing)}
    stocks={choosing !== null && typeof choosing !== "string"}
    labels={shelf.labels ?? []}
    current={shelf.current}
    instead={() => slotButton(chosenFor)}
    onfiles={filesInstead}
    onpaste={pastedInto}
    onpick={chosen}
    onclose={() => {
      pickerOpen = false;
      choosing = null;
    }}
  />
{/if}

{#if shelf.tidying}
  <TemplateWindow
    label={shelf.current}
    asked={{ kind: "tidy" }}
    onclose={() => (shelf.tidying = false)}
  />
{/if}

{#if deleting}
  {@const job = deleting}
  {@const asked = forgetting(job)}
  <Modal title={asked.title} onclose={keep}>
    <p class="confirm">{asked.text}</p>
    <div class="actions">
      <button class="btn" type="button" data-autofocus onclick={keep}>
        やめる
      </button>
      <button class="btn danger" type="button" onclick={() => void remove(job)}>
        消す
      </button>
    </div>
  </Modal>
{/if}

{#if settlingOn}
  {@const { job, n } = settlingOn}
  {@const asked = settling(job, n)}
  <Modal title={asked.title} onclose={keepTakes}>
    <p class="confirm">{asked.text}</p>
    <div class="actions">
      <button class="btn" type="button" data-autofocus onclick={keepTakes}>
        やめる
      </button>
      <button
        class="btn danger"
        type="button"
        onclick={() => void settle(job, n)}
      >
        本採用
      </button>
    </div>
  </Modal>
{/if}

{#if moving}
  {@const job = moving}
  <Modal title="ラベルを移す" onclose={closeMove}>
    {#if others.length === 0}
      <p class="nowhere">
        移す先のラベルがまだありません。題の行の「+」でラベルを足せます。
      </p>
    {/if}
    <div class="choices">
      {#each others as label, n (label.id)}
        <button
          class="choice"
          type="button"
          data-autofocus={n === 0 ? "" : undefined}
          onclick={() => void move(job, label.id)}
        >
          <span class="place">{label.name}</span>
          {#if label.r18}
            <span class="r18-mark">R18</span>
          {/if}
        </button>
      {/each}
    </div>
    {#if moveProblem}
      <p class="problem move-problem" role="alert">{moveProblem}</p>
    {/if}
  </Modal>
{/if}

<style lang="sass">
  .place
    min-width: 0
    overflow-wrap: anywhere

  .nowhere
    margin: 0
    color: var(--c-muted)
    font-size: var(--fs-sm)

  .move-problem
    margin-top: var(--sp-3)

  // Sticky mobile 3-tab bar right under the app header (hidden on desktop >= 800px)
  .mobile-nav
    position: sticky
    top: var(--header-h)
    z-index: 8
    display: grid
    grid-template-columns: repeat(3, minmax(0, 1fr))
    border-bottom: 1px solid var(--c-border)
    background: var(--c-wash-raised)

  .mobile-tab
    display: inline-flex
    align-items: center
    justify-content: center
    gap: var(--sp-1)
    height: 40px
    padding: 0 var(--sp-2)
    border: none
    border-bottom: 2px solid transparent
    background: transparent
    color: var(--c-muted)
    font-size: var(--fs-sm)
    font-weight: 500
    cursor: pointer
    white-space: nowrap

    &[aria-current="page"]
      border-bottom-color: var(--c-accent)
      color: var(--c-on-surface)

    &:hover
      background: var(--c-hover-1)

  .nav-count
    padding: 0 6px
    border-radius: var(--radius-full)
    background: var(--c-accent-subtle)
    color: var(--c-accent)
    font-size: var(--fs-xs)
    font-variant-numeric: tabular-nums
    line-height: 1.5

  @media (min-width: 800px)
    .mobile-nav
      display: none

  .desk
    display: grid
    grid-template-columns: minmax(0, 1fr)
    gap: var(--sp-4)

  // Narrow viewport: show only the active pane so there is zero scrolling between list & workbench
  // (during previewing, keep the playlist shelf below the sticky player so clips can be tapped)
  @media (max-width: 799.98px)
    .desk[data-mobile="create"]:not(.previewing)
      .shelf
        display: none

    .desk[data-mobile="list"]:not(.in-detail):not(.previewing),
    .desk[data-mobile="milestones"]:not(.in-detail):not(.previewing)
      .stage
        display: none

    .desk.in-detail
      .shelf
        display: none

  @media (max-width: 799.98px) and (min-height: 640px)
    .desk.previewing > .stage
      display: contents

    .desk.previewing .screen
      position: sticky
      top: var(--header-h)
      z-index: 5
      background: var(--c-surface)

  .shelf
    display: flex
    flex-direction: column
    gap: var(--sp-3)
    min-width: 0

  .stage
    display: flex
    flex-direction: column
    gap: var(--sp-3)
    min-width: 0

    > *
      flex-shrink: 0

  .stage-tabs
    position: sticky
    top: -4px
    z-index: 4
    display: flex
    gap: var(--sp-2)
    margin: -4px -4px 0
    padding: 4px 4px var(--sp-2)
    background: var(--c-surface)

  @media (max-width: 799.98px)
    .stage-tabs
      display: none

  .stage-tab
    padding: var(--sp-1) var(--sp-3)
    border: 1px solid var(--c-border)
    border-radius: var(--radius-full)
    background: var(--c-surface-raised)
    color: var(--c-muted)
    font-size: var(--fs-sm)
    font-weight: 500
    cursor: pointer

    &:hover
      background: var(--c-hover-1)

    &[aria-pressed="true"]
      border-color: var(--c-accent)
      background: var(--c-accent-subtle)
      color: var(--c-on-surface)

  // Sticky subheader for list filters and actions so they stay reachable while scrolling
  .shelf-bar
    position: sticky
    top: var(--header-h)
    z-index: 6
    display: flex
    flex-wrap: wrap
    align-items: center
    gap: var(--sp-2)
    min-height: var(--subheader-h)
    padding: var(--sp-2) 0
    border-bottom: 1px solid var(--c-border)
    background: var(--c-surface)

    &:first-child
      margin-top: calc(-1 * var(--sp-4))
      padding-top: var(--sp-3)

  @media (min-width: 768px)
    .shelf-bar:first-child
      margin-top: calc(-1 * var(--sp-5))
      padding-top: var(--sp-3)

  @media (max-width: 799.98px)
    .desk:not(.previewing) .shelf-bar
      top: calc(var(--header-h) + 41px)

    .desk.previewing .shelf-bar
      position: static
      margin-top: 0
      padding-top: var(--sp-2)

  .filters
    display: flex
    flex-wrap: wrap
    gap: var(--sp-1)
    min-width: 0

  .filter-btn
    display: inline-flex
    align-items: center
    gap: var(--sp-1)
    min-height: 32px
    padding: var(--sp-1) var(--sp-2)
    border: 1px solid var(--c-border)
    border-radius: var(--radius-full)
    background: var(--c-surface-raised)
    color: var(--c-muted)
    font-size: var(--fs-xs)
    font-weight: 500
    cursor: pointer
    white-space: nowrap

    &:hover
      background: var(--c-hover-1)

    &[aria-pressed="true"]
      border-color: var(--c-accent)
      background: var(--c-accent-subtle)
      color: var(--c-on-surface)

  .filter-count
    font-variant-numeric: tabular-nums
    color: var(--c-muted)

    &.accent
      color: var(--c-accent)
      font-weight: 700

  .shelf-tools
    display: flex
    align-items: center
    gap: var(--sp-1)
    margin-left: auto

  .reorder-btn
    &[aria-pressed="true"]
      background: var(--c-accent-subtle)
      color: var(--c-accent)

    &:disabled
      opacity: 0.4
      cursor: default

      &:hover
        background: transparent

  .empty-filter
    margin: var(--sp-4) 0
    color: var(--c-muted)
    font-size: var(--fs-sm)
    text-align: center

  .order
    display: flex
    flex-direction: column
    gap: var(--sp-2)
    min-width: 0

    > *
      flex-shrink: 0

    &[hidden]
      display: none

  .order-top
    display: flex
    align-items: center
    gap: var(--sp-2)

  .clear-btn
    margin-left: auto
    padding: var(--sp-1) var(--sp-3)
    font-size: var(--fs-xs)
    color: var(--c-muted)

  .screen
    min-width: 0
    scroll-margin-top: calc(var(--header-h) + var(--sp-4))
    --room: 50dvh

  @media (min-width: 800px)
    .desk
      grid-template-columns: minmax(0, 1fr) minmax(0, 1fr)
      align-items: start
      gap: var(--sp-5)
      max-width: none

      > :global(.state), > :global(.state-wrap)
        grid-column: 1 / -1

    .shelf
      grid-column: 1
      grid-row: 1

    .stage
      grid-column: 2
      grid-row: 1
      position: sticky
      top: calc(var(--header-h) + var(--sp-3))
      max-height: calc(100dvh - var(--header-h) - var(--sp-3) - var(--sp-4))
      margin: -4px
      padding: 4px
      overflow-y: auto
      overscroll-behavior: contain

    .screen
      --room: max(160px, calc(100dvh - var(--header-h) - 2 * var(--sp-5) - 140px))

  textarea
    width: 100%
    padding: var(--sp-2) var(--sp-3)
    border: 1px solid var(--c-border)
    border-radius: var(--radius-md)
    background: var(--c-surface-raised)
    color: var(--c-on-surface)
    font: inherit
    font-size: var(--fs-lg)
    line-height: 1.5
    resize: vertical

    &::placeholder
      color: var(--c-muted)

  .slots
    display: grid
    grid-template-columns: repeat(auto-fill, minmax(132px, 1fr))
    gap: var(--sp-2)

  .options
    display: flex
    flex-wrap: wrap
    align-items: center
    gap: var(--sp-2) var(--sp-3)

  fieldset
    display: flex
    flex-wrap: wrap
    align-items: center
    gap: var(--sp-1)
    min-width: 0
    margin: 0
    padding: 0
    border: none

  legend
    float: left
    margin-right: var(--sp-2)
    padding: 0
    color: var(--c-muted)
    font-size: var(--fs-sm)

  .kind
    align-self: flex-start

    legend
      position: absolute
      width: 1px
      height: 1px
      margin: 0
      overflow: hidden
      clip-path: inset(50%)
      white-space: nowrap

  fieldset label
    cursor: pointer

    input
      position: absolute
      opacity: 0
      pointer-events: none

    span
      display: block
      padding: 3px var(--sp-3)
      border: 1px solid var(--c-border)
      border-radius: var(--radius-full)
      font-size: var(--fs-sm)
      line-height: 1.45
      white-space: nowrap

    &:hover span
      background: var(--c-hover-1)

    input:checked + span
      border-color: var(--c-accent)
      background: var(--c-accent-subtle)

    input:focus-visible + span
      outline: 2px solid var(--c-accent)
      outline-offset: 2px

  .submit-row
    display: flex
    flex-wrap: wrap
    align-items: center
    gap: var(--sp-3)

  .models
    flex: 1 1 auto
    min-width: 0

    label span
      max-width: 16em
      overflow: hidden
      text-overflow: ellipsis

  .all-models
    padding: var(--sp-1) var(--sp-3)
    border: 1px dashed var(--c-border)
    border-radius: var(--radius-full)
    background: transparent
    color: var(--c-muted)
    font-size: var(--fs-sm)
    line-height: 1.6
    cursor: pointer
    white-space: nowrap

    &:hover
      background: var(--c-hover-1)
      color: var(--c-on-surface)

    &[aria-pressed="true"]
      border-style: solid
      border-color: var(--c-accent)
      background: var(--c-accent-subtle)
      color: var(--c-accent)

  .go
    display: flex
    align-items: center
    gap: var(--sp-3)
    margin-left: auto

  .primary
    flex-shrink: 0
    padding: 10px var(--sp-5)
    border-color: var(--c-accent)
    background: var(--c-accent)
    color: var(--c-surface)
    font-size: var(--fs-lg)
    font-weight: 600

    &:hover:not(:disabled)
      background: var(--c-accent)
      filter: brightness(1.1)

  .more
    color: var(--c-muted)
    font-size: var(--fs-sm)

    summary
      width: fit-content
      cursor: pointer

    label
      display: flex
      align-items: center
      gap: var(--sp-2)
      margin-top: var(--sp-2)
      color: var(--c-on-surface)

    .seed input
      width: 12em
      padding: var(--sp-1) var(--sp-2)
      border: 1px solid var(--c-border)
      border-radius: var(--radius-sm)
      background: var(--c-surface-raised)
      color: var(--c-on-surface)
      font-size: var(--fs-sm)

  .problem
    margin: 0
    padding: var(--sp-2)
    border-radius: var(--radius-sm)
    background: var(--c-danger-subtle)
    color: var(--c-danger)
    font-size: var(--fs-sm)

  .list-problem
    position: sticky
    top: calc(var(--header-h) + var(--subheader-h) + var(--sp-3) + var(--stuck, 0px))
    z-index: 5

  .file
    position: absolute
    width: 1px
    height: 1px
    opacity: 0
    pointer-events: none

  .stale
    margin: 0
    color: var(--c-muted)
    font-size: var(--fs-sm)

  .newer
    display: flex
    flex-wrap: wrap
    align-items: center
    justify-content: space-between
    gap: var(--sp-1) var(--sp-2)
    padding: var(--sp-1) var(--sp-1) var(--sp-1) var(--sp-3)
    border: 1px solid var(--c-border)
    border-radius: var(--radius-md)
    background: var(--c-surface-raised)
    font-size: var(--fs-sm)

    p
      margin: 0

  .export, .zoning
    display: flex
    flex-wrap: wrap
    align-items: center
    gap: 0 var(--sp-2)
    scroll-margin-top: calc(var(--header-h) + var(--sp-3))
    padding: var(--sp-1) var(--sp-1) var(--sp-1) var(--sp-3)
    border: 1px solid var(--c-border)
    border-radius: var(--radius-md)
    background: var(--c-surface-raised)
    font-size: var(--fs-sm)

    details
      flex-basis: 100%
      padding-bottom: var(--sp-2)
      color: var(--c-muted)

    summary
      width: fit-content
      cursor: pointer

    .reason
      margin: var(--sp-2) var(--sp-2) 0 0
      overflow-wrap: anywhere
      color: var(--c-danger)

  .export-line
    display: flex
    flex: 1 1 0
    flex-wrap: wrap
    align-items: center
    gap: var(--sp-1) var(--sp-2)
    min-width: 0
    min-height: 36px
    margin: 0
    overflow-wrap: anywhere

    .spinner
      flex-shrink: 0
      margin-right: 0

    &.danger
      color: var(--c-danger)

  .zoning .export-line
    flex-wrap: nowrap

    :global(.icon)
      flex-shrink: 0

  .export-actions
    display: flex
    flex-shrink: 0
    gap: var(--sp-1)

  .confirm
    margin: 0 0 var(--sp-4)
    font-size: var(--fs-sm)

  .actions
    display: flex
    justify-content: flex-end
    gap: var(--sp-2)
</style>
