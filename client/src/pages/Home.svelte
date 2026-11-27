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
    retake,
    settleOn,
    startExport,
    writePrompt,
    type Export,
    type Job,
    type Kind,
    type Shape,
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
  import JobList from "../lib/JobList.svelte";
  import { keeper } from "../lib/keep";
  import { labelProblem, zoneLine } from "../lib/labels";
  import Modal from "../lib/Modal.svelte";
  import Picker from "../lib/Picker.svelte";
  import { closesStage, sequence, sources, taken } from "../lib/preview";
  import Preview from "../lib/Preview.svelte";
  import PromptEditor from "../lib/PromptEditor.svelte";
  import { refreshHold, refreshLabels, shelf } from "../lib/shelf.svelte";
  import Slot from "../lib/Slot.svelte";
  import { heard } from "../lib/stale";
  import {
    addsTo,
    forgetting,
    madeAs,
    replaced,
    settling,
    takeFile,
    type Last,
  } from "../lib/takes";
  import {
    addRefs,
    draftFrom,
    draftModel,
    emptyDraft,
    formKind,
    goneAt,
    leftText,
    lost,
    orderForm,
    outdated,
    overwrites,
    placeName,
    promptForm,
    refsRoom,
    refusalText,
    sameness,
    scrollToShow,
    slotId,
    stillName,
    unfinished,
    unready,
    untouched,
    wanted,
    writtenFrom,
    type Draft,
    type Pick,
    type Pictures,
    type Place,
    type Target,
    type Wanted,
  } from "../lib/view";

  /** How often the list is read while a video is in the making. */
  const POLL_MS = 1500;
  /** Where the page notes the version it was read anew for: it is read anew once for one. */
  const RELOADED = "video-desk:reloaded-for";
  /** Every how many polls it is read while nothing is under way. */
  const IDLE_EVERY = 4;

  const SHAPES: { value: Shape; label: string }[] = [
    { value: "wide", label: "横" },
    { value: "tall", label: "縦" },
    { value: "square", label: "正方形" },
  ];

  const info = $derived(shelf.info);
  /** The jobs under the open tab, in the order of its label. `null` until they are read: another tab's are never shown in their place. */
  let jobs = $state<Job[] | null>(null);
  /** The ids of the jobs an export of the open tab's label joins, in the order it joins them. */
  let videos = $state<string[]>([]);
  let list = $state<JobList | undefined>();
  /** The ids of the videos an export of the open tab's label joins, as they are played one after the other. */
  const played = $derived(sequence(jobs ?? [], videos));
  /** The videos of the open tab are being played one after the other: the stage is where the form was. */
  const previewing = $derived(shelf.preview === shelf.current && jobs !== null);
  let player = $state<Preview | undefined>();
  /** What holds the stage on the page. */
  let screen = $state<HTMLElement | undefined>();
  /** The id of the video on the stage. */
  let onStage = $state<string | null>(null);
  /** What holds the list. */
  let shelfBox = $state<HTMLElement | undefined>();
  /** How much of the window the stage takes from the list below it, in px. */
  let stuck = $state(0);
  /** Why the videos on the stage cannot be written to the depot now. */
  const exportBlocked = $derived.by(() => {
    const label = shelf.labels?.find((label) => label.id === shelf.current);
    return label
      ? exportBlock(info, { ...label, videos: played.length })
      : null;
  });
  /** The label of the open tab, as the labels were read last. */
  const opened = $derived(
    shelf.labels?.find((label) => label.id === shelf.current) ?? null,
  );
  /** Where making the depot's label R18 stands, for the open tab's label made R18. */
  const zoning = $derived(opened ? zoneLine(opened) : null);
  /** The new order of the list was not kept. */
  let orderProblem = $state<string | null>(null);
  /** The version of video-desk that answers, when it is another than the page was built for and the page was not read anew: it holds something of the user's. */
  let newer = $state<string | null>(null);
  let failed = $state(false);
  /** The last export of the open tab's label: its videos, joined and written to the depot. */
  let exported = $state<Export | null>(null);
  /** Why an export did not begin. */
  let exportProblem = $state<string | null>(null);
  let draft = $state<Draft | null>(null);
  /** The desk makes stills: its settings name an image model. */
  const stills = $derived((info?.image_models.length ?? 0) > 0);
  /** The form orders a still. */
  const still = $derived(stills && draft?.kind === "still");
  /** What the form orders: its places, and where a picture of a job can be sent, follow it. */
  const ordering = $derived<Kind>(still ? "still" : "video");
  /** The models the form offers for what it orders. */
  const offered = $derived(
    (still ? info?.image_models : info?.models)?.map((model) => model.name) ??
      [],
  );
  /** What the form held on the other side: the R18 tabs and the others each keep their own, so that words and pictures written for an R18 label never show under another tab. */
  let shelved: Draft | null = null;
  /** The tab the form was last shown under, and whether its label was R18. */
  let formOf: { id: string; r18: boolean } | null = null;
  /** Counts the readings of the list, and names the newest one whose answer was shown. */
  let reading = 0;
  let shown = 0;
  /** How many presses of 作る are still to reach the server: they are sent one after the other. */
  let pending = $state(0);
  const sending = $derived(pending > 0);
  /** Where the presses of 作る wait for the ones before them. */
  let line: Promise<void> = Promise.resolve();
  /** The job the form was last ordered as, or put back from: while the form orders the same, 作る gives it another take. Forgotten when the page is read anew. */
  let last: Last | null = null;
  let problem = $state<string | null>(null);
  /** The LLM is writing the prompt of the form, and what breaks that off. */
  let writing = $state(false);
  let writer: AbortController | null = null;
  /** Why no prompt was written. */
  let writeProblem = $state<{ text: string; reason: string | null } | null>(
    null,
  );
  /** What the user is asked before something takes the place of a prompt they wrote: the question, and what a yes does. */
  let question = $state<{
    title: string;
    text: string;
    yes: string;
    run: () => void;
  } | null>(null);
  let editor = $state<PromptEditor | undefined>();
  let now = $state(Date.now() / 1000);
  /** The slot a picture is being chosen for. */
  let choosing = $state<Target | null>(null);
  /** The slot a picture was last chosen for: its button has the focus again when the picture went in, from the window or from a file. */
  let chosenFor: Target | null = null;
  let pickerOpen = $state(false);
  /** The job that is to be deleted, with every take of it. */
  let deleting = $state<Job | null>(null);
  /** The take that is to be settled on, every other take of its job deleted. */
  let settlingOn = $state<{ job: Job; n: number } | null>(null);
  /** The job that is being put under another label. */
  let moving = $state<Job | null>(null);
  let moveProblem = $state<string | null>(null);
  const others = $derived(
    (shelf.labels ?? []).filter((label) => label.id !== shelf.current),
  );
  let fileInput = $state<HTMLInputElement | undefined>();
  let words = $state<HTMLTextAreaElement | undefined>();
  let form = $state<HTMLFormElement | undefined>();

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
      // not shown: the answer for a tab that was left in the meantime, one that is older
      // than what is on screen, and one from before a new order of the list was kept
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

  /** The list was changed here: answers that are still on their way show it as it was. */
  function outdate() {
    shown = reading;
  }

  // The form follows the tab between labels of one kind. Between an R18 label and another
  // one it is put aside, and what was put aside on that side comes back.
  $effect(() => {
    const id = shelf.current;
    const label = shelf.labels?.find((label) => label.id === id);
    if (!label) {
      return;
    }
    untrack(() => {
      if (info && formOf && formOf.id !== id && formOf.r18 !== label.r18) {
        // the models are no part of what was written: they go along to the other side
        const model = draft?.model ?? info.default_model;
        const imageModel = draft?.imageModel ?? info.default_image_model ?? "";
        [draft, shelved] = [shelved ?? emptyDraft(info), draft];
        draft.model = model;
        draft.imageModel = imageModel;
        problem = null;
        // a prompt that is being written is for the form that was put aside
        leaveWriting();
      }
      formOf = { id, r18: label.r18 };
    });
  });

  // Another tab: its jobs are read, and the ones on screen go at once.
  $effect(() => {
    void shelf.current;
    untrack(() => {
      outdate();
      // the stage shows the videos of the tab it was opened under, and of no other
      if (shelf.preview !== shelf.current) {
        leavePreview();
      }
      jobs = null;
      videos = [];
      exported = null;
      exportProblem = null;
      orderProblem = null;
      failed = false;
      void load();
    });
  });

  // The videos begin to play one after the other: the ones in the list fall silent, and
  // the stage comes into sight.
  $effect(() => {
    if (previewing) {
      untrack(() => {
        document
          .querySelectorAll<HTMLVideoElement>("#panel .jobs video")
          .forEach((video) => video.pause());
        void tick().then(() => screen?.scrollIntoView({ block: "nearest" }));
      });
    }
  });

  // A stage that stays in sight above the list takes that much of the window from it.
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

  // Nothing is left to play: the stage closes.
  $effect(() => {
    if (previewing && played.length === 0) {
      untrack(leavePreview);
    }
  });

  // The video on the stage is kept in sight in the list, where the stage stays in sight
  // with it: also when the stage takes more or less of the window than it did.
  $effect(() => {
    const id = onStage;
    void stuck;
    if (id !== null) {
      untrack(() => keepInSight(id));
    }
  });

  /** Whether reading the page anew loses nothing of the user's: the form holds no words or pictures, no window or menu is open, nothing is sent or written, played or held. */
  function quiet(): boolean {
    const open = document.querySelector(
      '[role="dialog"], [role="menu"], .held',
    );
    return (
      (!draft || untouched(draft)) &&
      !sending &&
      !writing &&
      !previewing &&
      open === null
    );
  }

  /** Reads the page anew for `version`, and notes that it did: it is not read anew for it again by itself. */
  function readAnew(version: string) {
    sessionStorage.setItem(RELOADED, version);
    browser.reload();
  }

  // The server was updated while the page stayed open: the page reads itself anew, unless it
  // would lose something of the user's, when it offers that instead.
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
      // the depot is being asked to make a label R18: what it answers is read soon
      const asking = shelf.labels?.some(
        (label) =>
          label.depot_mark !== null && label.depot_mark.failure === null,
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
    // back in sight: what another page did to the list meanwhile is read at once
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

  /** Puts `pick` in the slot of `target` of the form, or of `into`, a form the page may no longer show. */
  function put(target: Target, pick: Pick | null, into: Draft | null = draft) {
    if (!into) {
      return;
    }
    if (typeof target === "string") {
      release(into[target]);
      into[target] = pick;
    } else if (pick === null) {
      release(into.refs[target.ref]);
      into.refs.splice(target.ref, 1);
    } else if (target.ref < into.refs.length) {
      release(into.refs[target.ref]);
      into.refs[target.ref] = pick;
    } else {
      into.refs.push(pick);
    }
  }

  function fromFile(file: File): Pick {
    return { kind: "file", file, url: URL.createObjectURL(file) };
  }

  /** A copy of a picture of a job, with the depot item the picture came from; or a picture that could not be had. */
  type Got = { file: File; depot: string | null } | "gone";

  /** What the form holds of a picture it fetched a copy of: the copy, or a picture that is gone. */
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

  /** The server said the picture of `slot` is gone: the slot of `into` that held it says so, to choose another. */
  function goneFrom(into: Draft, slot: string | null) {
    const target = goneAt(slot);
    // a picture that was taken off meanwhile is not put back as one that is gone
    const holds =
      typeof target === "string"
        ? into[target] !== null
        : target !== null && target.ref < into.refs.length;
    if (target !== null && holds) {
      put(target, { kind: "gone" }, into);
    }
  }

  /** Puts reference pictures after the ones already there, as many as one video takes. */
  function addMany(picks: Pick[]) {
    if (!draft || !info || picks.length === 0) {
      return;
    }
    const most = refsRoom(draft, info);
    const { refs, left } = addRefs(draft.refs, picks, most);
    draft.refs = refs;
    left.forEach(release);
    problem = left.length > 0 ? leftText(left.length, most) : null;
  }

  /** How many pictures the slot takes at once: every free place for a new reference picture, else one. */
  function room(target: Target | null): number {
    if (!draft || !info || target === null || typeof target === "string") {
      return 1;
    }
    return target.ref < draft.refs.length
      ? 1
      : refsRoom(draft, info) - draft.refs.length;
  }

  /** Opens the file dialog for the slot being chosen for. */
  function openFiles() {
    if (fileInput) {
      // set here and not in the markup: the dialog opens before the markup would follow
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

  /** The user turns from the depot to files: the pictures marked so far go in first. */
  function filesInstead(marked: Pick[]) {
    pickerOpen = false;
    if (draft && info && room(choosing) > 1) {
      addMany(marked);
      if (draft.refs.length >= refsRoom(draft, info)) {
        choosing = null;
        return;
      }
      choosing = { ref: draft.refs.length };
    }
    openFiles();
  }

  function chosen(picks: Pick[]) {
    if (choosing !== null && room(choosing) > 1) {
      addMany(picks);
    } else if (choosing !== null && picks.length > 0) {
      put(choosing, picks[0]);
    }
    pickerOpen = false;
    choosing = null;
  }

  /** Pictures pasted while the window is open go in as files chosen from it would: after the pictures marked so far. */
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

  /** What chooses the picture of the slot of `target`, as the form stands now. */
  function slotButton(target: Target | null): HTMLElement | null {
    if (target === null || !draft) {
      return null;
    }
    return (
      document
        .getElementById(slotId(target, draft.refs.length))
        ?.querySelector("button") ?? null
    );
  }

  /** Changes what the slot of `target` holds, by `how`. The focus that went with the slot's button is put on the slot again, or on the picture that took its place. */
  async function change(target: Target, how: () => void) {
    how();
    await tick();
    regain(slotButton(target));
  }

  /** Takes the picture of `target` off. */
  const clear = (target: Target) => change(target, () => put(target, null));

  /** Puts the first of the files dropped or pasted onto the slot of `target` in it. */
  const putFile = (target: Target, files: File[]) =>
    change(target, () => put(target, fromFile(files[0])));

  /** The form is back where the stage was. */
  function leavePreview() {
    shelf.preview = null;
    onStage = null;
  }

  /** Closes the stage. The focus goes to the tab it was opened from. */
  function closePreview() {
    leavePreview();
    document.getElementById(`tab-${shelf.current}`)?.focus();
  }

  /** Escape closes the stage wherever the focus is on the page. A window or a menu over the page, or a card in hand, gives way first. */
  function closeOnEscape(event: KeyboardEvent) {
    if (!previewing) {
      return;
    }
    const layered =
      list?.sorting() === true ||
      document.querySelector('[aria-modal="true"], .menu') !== null;
    if (closesStage(event, layered)) {
      event.preventDefault();
      closePreview();
    }
  }

  /** From the stage on to the depot: the stage closes, and the page shows how the writing goes. */
  async function exportPlayed() {
    const label = shelf.current;
    closePreview();
    await begin(label);
    await tick();
    document.querySelector(".export")?.scrollIntoView({ block: "nearest" });
  }

  /** Scrolls the list so far that the card of job `id` is in sight. Not under a drag, and not where the stage would go out of sight with it. */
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

  /** Brings the words of the form into sight where they are not: under the list on a narrow window the form may be far up, and a form taller than the window may be scrolled in itself. The stage gives way to the form first. */
  async function showForm() {
    leavePreview();
    await tick();
    if (!form || !words) {
      return;
    }
    form.scrollTop = 0;
    const header = document.querySelector("header")?.getBoundingClientRect();
    const top = (header?.bottom ?? 0) + 16;
    const by = scrollToShow(
      words.getBoundingClientRect(),
      top,
      window.innerHeight,
    );
    if (by !== 0) {
      window.scrollBy({ top: by, behavior: "smooth" });
    }
  }

  /** Puts a picture where it is used next: where the order begins from or where a video ends, in the shape of the job it comes from, or after the reference pictures. The form goes on ordering what it orders. */
  function use(job: Job, to: Place, pick: Pick) {
    if (!draft) {
      return;
    }
    problem = null;
    if (to === "ref") {
      addMany([pick]);
    } else {
      put(to, pick);
      draft.shape = job.shape;
    }
    void showForm();
  }

  /** A frame cut out of a job's video becomes a picture of the next order. */
  function useFrame(job: Job, to: Place, file: File) {
    use(job, to, fromFile(file));
  }

  /** The still take `n` of a job made becomes a picture of the next order: a copy of it, which the form holds once that take is deleted. */
  async function useStill(job: Job, to: Place, n: number) {
    const side = formOf?.r18;
    const file = await fetchPicture(takeFile(job, n), stillName(job.id, n));
    const pick: Pick = file ? fromFile(file) : { kind: "gone" };
    if (formOf?.r18 === side) {
      use(job, to, pick);
      return;
    }
    // the form of the other side of the zone came meanwhile: the copy goes into the form of
    // its own side, which comes back with its tabs
    const into = shelved;
    if (!into || !info) {
      release(pick);
    } else if (to === "ref") {
      const { refs, left } = addRefs(into.refs, [pick], refsRoom(into, info));
      into.refs = refs;
      left.forEach(release);
    } else {
      put(to, pick, into);
      into.shape = job.shape;
    }
  }

  /** Gives up what is under way about the prompt of the form: the form is another one now. */
  function leaveWriting() {
    writer?.abort();
    writeProblem = null;
    question = null;
  }

  /** Asks before the prompt the user wrote is replaced. */
  function ask(asked: NonNullable<typeof question>) {
    question = asked;
  }

  /** Closes the question. The window gives the focus back to what asked it. */
  function closeQuestion() {
    question = null;
  }

  function answerYes() {
    const run = question?.run;
    closeQuestion();
    run?.();
  }

  /** Has the LLM write the prompt of the form. Asks first when that would take the place of words the user wrote. */
  function askWrite() {
    if (draft && overwrites(draft)) {
      ask({
        title: "prompt を書き直す",
        text: "今の prompt は、新しく書かれた文に置き換わります。",
        yes: "書き直す",
        run: () => void write(),
      });
    } else {
      void write();
    }
  }

  /** Has the LLM write the prompt of the form, and puts it where it is changed. No video is made. */
  async function write() {
    if (!draft || writing) {
      return;
    }
    // the form it is written for: by the time it arrives, another may be shown
    const target = draft;
    const gone = lost(target);
    if (gone !== null) {
      writeProblem = { text: gone, reason: null };
      return;
    }
    const from = writtenFrom(target);
    const mine = new AbortController();
    writer = mine;
    writing = true;
    writeProblem = null;
    // what an order lacked may be just what is being written
    problem = null;
    try {
      const written = await writePrompt(
        promptForm(target, shelf.current),
        mine.signal,
      );
      if (target === draft) {
        target.prompt = written.prompt;
        target.filled = written.prompt;
        target.wrote = {
          gist: written.gist,
          leftOut: written.left_out,
          differs: written.differs,
          from,
        };
        // on into the prompt, unless the user has gone on with something else meanwhile
        if (editor?.awaited()) {
          await tick();
          editor.focus();
        }
      }
    } catch (error) {
      if (!mine.signal.aborted) {
        if (error instanceof Refused && error.error === "llm_unavailable") {
          writeProblem = {
            text: "prompt を書けませんでした",
            reason: error.message,
          };
        } else {
          if (error instanceof Refused && error.error === "picture_gone") {
            goneFrom(target, error.slot);
          }
          writeProblem = {
            text:
              error instanceof Refused
                ? refusalText(
                    error.error,
                    error.slot,
                    error.message,
                    target.kind,
                  )
                : "送れませんでした。もう一度試してください",
            reason: null,
          };
        }
      }
    } finally {
      writing = false;
      writer = null;
    }
  }

  /** One press of 作る: the form as it was when it was pressed. */
  interface Press {
    draft: Draft;
    form: FormData;
    /** What it orders ({@link sameness}). */
    order: string;
    seed: string;
    /** The model a take of it is added with: the form's, whichever model the job has. */
    model: string;
    prompt: string;
  }

  /** Orders what the form holds. Each press is sent after the one before it has its answer: a press that orders what the one before it did gives that job another take. */
  function order(ordered: Draft) {
    problem = info ? unready(ordered, info) : null;
    if (problem !== null) {
      return;
    }
    const label = shelf.current;
    const press: Press = {
      draft: ordered,
      form: orderForm(ordered, label),
      order: sameness(ordered, label),
      seed: ordered.seed.trim(),
      model: draftModel(ordered),
      prompt: ordered.prompt,
    };
    pending += 1;
    line = line.then(() => place(press)).finally(() => (pending -= 1));
  }

  /** Sends one press of 作る: another take of the job it orders again, of the model of the form, or a new job. */
  async function place(press: Press) {
    try {
      const to = addsTo(last, press.order, jobs);
      // a seed the server does not read goes with a new order, which says why
      const seeded = press.seed === "" || /^\d+$/.test(press.seed);
      let job =
        to !== null && seeded
          ? await addTake(
              to,
              press.seed || undefined,
              press.model || undefined,
            ).catch((error: unknown) => {
              // the job went meanwhile: the press makes a new one
              if (error instanceof Refused && error.error === "not_found") {
                return null;
              }
              throw error;
            })
          : null;
      const added = job !== null;
      job ??= await postOrder(press.form);
      last = { id: job.id, order: press.order };
      // the prompt is on the job now: nothing of it is lost when the form gets another
      press.draft.filled = press.prompt;
      void showJob(job, added);
    } catch (error) {
      if (error instanceof Refused && error.error === "picture_gone") {
        goneFrom(press.draft, error.slot);
      }
      problem =
        error instanceof Refused
          ? refusalText(
              error.error,
              error.slot,
              error.message,
              press.draft.kind,
            )
          : "送れませんでした。もう一度試してください";
    }
  }

  /** Shows a job as an answer has it: in its place, or last when it is new, and brings it into sight. */
  async function showJob(job: Job, known: boolean) {
    if (job.label !== shelf.current) {
      return;
    }
    outdate();
    const listed = jobs ?? [];
    // a new job goes last: it is joined after the others
    jobs = known ? replaced(listed, job) : [...listed, job];
    await tick();
    document
      .getElementById(`job-${job.id}`)
      ?.scrollIntoView({ block: "nearest", behavior: "smooth" });
  }

  /** The takes that are being made again, by their jobs and seeds, until the desk answers: a press meanwhile makes none more. */
  const remaking = new Set<string>();

  /** Gives a job another take with the seed of its take `n`, last: that take is made again. The take on show stays. */
  async function makeAgain(job: Job, n: number) {
    const seed = job.takes.find((take) => take.n === n)?.seed;
    const key = `${job.id} ${seed}`;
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
      // the job or the take went meanwhile: the list says how it stands
      outdate();
      await load();
    } finally {
      remaking.delete(key);
    }
  }

  /** Gives a job another take, with a fresh seed: of the model named, or of the job's own (`null`). Each press is one take, sent at once. */
  function again(job: Job, model: string | null) {
    return added(addTake(job.id, undefined, model ?? undefined));
  }

  /** Gives a job a take of each of the models named, with fresh seeds, in one request: all of them, or none. */
  function makeWith(job: Job, models: string[]) {
    return added(
      models.length === 1
        ? addTake(job.id, undefined, models[0])
        : addTakes(job.id, models),
    );
  }

  /** Shows the job a request gave takes, as it answers it. */
  async function added(asked: Promise<Job>) {
    try {
      const fresh = await asked;
      if (fresh.label === shelf.current) {
        outdate();
        jobs = replaced(jobs ?? [], fresh);
      }
    } catch {
      // the job went meanwhile, or was not changed: the list says how it stands
      outdate();
      await load();
    }
  }

  /** The form is ordered with its prompt, and that prompt is still being written. */
  const unwritten = $derived(writing && (draft?.edit ?? false));

  /** Orders what the form holds, unless it is being sent, or waits for its prompt. */
  function submit() {
    if (draft && !unwritten) {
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

  /** Counts the presses of the pencils: the copies of the last one pressed are the ones that go into the form. */
  let editing = 0;

  /** Copies of the pictures of a job, in the slots they go in. */
  async function copiesOf(job: Job): Promise<Pictures<Got>> {
    const copy = async (want: Wanted): Promise<Got> => {
      const file = await fetchPicture(want.url, want.name);
      return file ? { file, depot: want.depot } : "gone";
    };
    const wants = wanted(job);
    const [first, last, refs] = await Promise.all([
      wants.first && copy(wants.first),
      wants.last && copy(wants.last),
      Promise.all(wants.refs.map(copy)),
    ]);
    return { first, last, refs };
  }

  /** Puts a job back into the form to be changed, with copies of its pictures: the form holds them once the job is deleted. Asks first when that would take the place of a prompt the user wrote. */
  function edit(job: Job, from: "instruction" | "prompt") {
    if (!info || !draft) {
      return;
    }
    const mine = ++editing;
    const side = formOf?.r18;
    // fetched at once, while the question is still to be answered
    const copies = copiesOf(job);
    const next = draftFrom(job, from, info, draft.model, draft.imageModel);
    // the words and the pictures go in together: an order without the pictures is never made
    const fill = async () => {
      const got = await copies;
      if (mine !== editing) {
        return;
      }
      const slot = (one: Got | null) => (one === null ? null : held(one));
      const filled = {
        ...next,
        first: slot(got.first),
        last: slot(got.last),
        refs: got.refs.map(held),
      };
      if (formOf?.r18 === side) {
        putBack(filled, from, job);
        return;
      }
      // the form of the other side of the zone came meanwhile: the job goes into the form of
      // its own side, which comes back with its tabs
      if (shelved) {
        [shelved.first, shelved.last, ...shelved.refs].forEach(release);
      }
      filled.kind = info ? formKind(filled.kind, info) : filled.kind;
      shelved = filled;
    };
    if (overwrites(draft) && next.prompt !== draft.prompt) {
      ask({
        title: "prompt を置き換える",
        text: `今の prompt は、この${job.kind === "still" ? "静止画" : "動画"}の内容に置き換わります。`,
        yes: "置き換える",
        run: () => void fill(),
      });
    } else {
      void fill();
    }
  }

  /** Makes `next` the form, and brings what is to be changed into sight. As it is, the form orders `job` again: 作る gives it another take. */
  function putBack(next: Draft, from: "instruction" | "prompt", job: Job) {
    if (draft) {
      [draft.first, draft.last, ...draft.refs].forEach(release);
    }
    leaveWriting();
    // a still that is put back on a desk that offers none any more is worded as a video
    next.kind = info ? formKind(next.kind, info) : next.kind;
    draft = next;
    last = madeAs(job, next)
      ? { id: job.id, order: sameness(next, shelf.current) }
      : null;
    problem = null;
    // to the prompt when that is what was asked for, or all the job has
    const toPrompt =
      next.edit && (from === "prompt" || next.instruction === "");
    void showForm().then(() =>
      toPrompt ? editor?.focus() : words?.focus({ preventScroll: true }),
    );
  }

  /** The new orders that are still to be kept, by label: until the server has one, what it answers for the label is the order that was. */
  const orders = keeper<{ ids: string[]; moved: string }>(
    (label, order) => putOrder(label, order.ids),
    async (label, order, kept) => {
      if (!kept) {
        // said under whichever tab is open by now: the order goes back without a word otherwise
        orderProblem = "順番を保存できませんでした。もう一度入れ替えてください";
      }
      if (label !== shelf.current) {
        return;
      }
      // the order the server has: the new one, or the one that was
      outdate();
      await load();
      if (!kept) {
        await tick();
        list?.grasp(order.moved);
      }
    },
  );

  /** Puts the jobs of the open tab in another order, at once on the page and then on the server. `moved`: the job that changed its place. */
  function arrange(ids: string[], moved: string) {
    const known = new Map((jobs ?? []).map((job) => [job.id, job]));
    outdate();
    jobs = ids.flatMap((id) => known.get(id) ?? []);
    videos = ids.filter((id) => videos.includes(id));
    orderProblem = null;
    orders.put(shelf.current, { ids, moved });
  }

  /** Stops every take of a job that is not over. */
  async function cancel(job: Job) {
    await cancelJob(job.id).catch(() => undefined);
    outdate();
    await load();
  }

  /** Asks before a job is deleted. */
  function askDelete(job: Job) {
    deleting = job;
  }

  /** Closes the question about deleting. The window gives the focus back to what asked it. */
  function keep() {
    deleting = null;
  }

  /** Where the focus goes once job `id`, at place `at` of the list, changed or went: to the take on show in its card, or its row, or to the row of the job that took its place, or to the words of the form when no job is left. */
  function inPlaceOf(id: string, at: number): HTMLElement | null {
    const card = document.getElementById(`job-${id}`);
    return (
      card?.querySelector<HTMLElement>(".takes input:checked") ??
      card?.querySelector<HTMLElement>(":scope > .toggle") ??
      besides(id, at)
    );
  }

  /** The row that takes the place of job `id`, at place `at` of the list, as it goes: the next one, or the one before the last, or the words of the form when no other job is left. A job that stays until its take in the making has stopped is passed over. */
  function besides(id: string, at: number): HTMLElement | null {
    const rows = Array.from(
      document.querySelectorAll<HTMLElement>("#panel .jobs > li > .toggle"),
    ).filter((row) => row.parentElement?.id !== `job-${id}`);
    return rows[Math.min(at, rows.length - 1)] ?? words ?? null;
  }

  /**
   * Deletes a job with every take of it: once `asked`, or at once. The focus goes on to the job
   * that takes its place in the list, also while the job stays until its take in the making has
   * stopped: from what asked, and from the job; where it is on anything else, it stays there.
   */
  async function remove(job: Job, asked = true) {
    deleting = null;
    const at = (jobs ?? []).findIndex((one) => one.id === job.id);
    const card = document.getElementById(`job-${job.id}`);
    const from = asked || (card?.contains(document.activeElement) ?? false);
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

  /** Deletes take `n` of a job at once, and the job with its last take. Where the focus went with the take, it goes on to the take on show, or the job's row, or the job that takes its place. */
  async function forgetTake(job: Job, n: number) {
    const at = (jobs ?? []).findIndex((one) => one.id === job.id);
    await deleteTake(job.id, n).catch(() => undefined);
    outdate();
    await load();
    await tick();
    regain(inPlaceOf(job.id, at));
  }

  /** Asks before take `n` of a job is settled on. */
  function askSettle(job: Job, n: number) {
    settlingOn = { job, n };
  }

  /** Closes the question about settling. The window gives the focus back to what asked it. */
  function keepTakes() {
    settlingOn = null;
  }

  /** Settles on take `n` of a job: every other take of it goes. The focus stays on the take, or goes on to the job's row once its takes are no longer listed. */
  async function settle(job: Job, n: number) {
    settlingOn = null;
    const at = (jobs ?? []).findIndex((one) => one.id === job.id);
    await settleOn(job.id, n).catch(() => undefined);
    outdate();
    await load();
    await tick();
    regain(inPlaceOf(job.id, at));
  }

  /** The jobs the server answered a take that was adopted with, by their ids, until the page takes them. */
  const adopted = new Map<string, Job>();
  /** The takes that are to be adopted, by the jobs' ids: sent one at a time, so that the take asked for last is the one that stays. */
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

  /** Adopts take `n`: it is the job's video for now, and the other takes stay. */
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
    outdate();
    jobs = (jobs ?? []).filter((other) => other.id !== job.id);
    // what opened the window went with the job: the job that takes its place has the focus
    await tick();
    regain(inPlaceOf(job.id, at));
    await load();
  }

  /** Begins to write a label's videos to the depot. One that is under way already is shown as it stands. */
  async function begin(label: string) {
    exportProblem = null;
    try {
      const started = await startExport(label);
      if (label === shelf.current) {
        outdate();
        exported = started;
        // the tab may have been opened for this: its list is read now, not at the next poll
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

  /** Puts away what the page says about an export that has ended. */
  async function putAway() {
    if (exportProblem !== null) {
      exportProblem = null;
      return;
    }
    await forgetExport(shelf.current).catch(() => undefined);
    outdate();
    exported = null;
    await load();
  }

  /** The line about the export, and the reason behind a failure. */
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

  /** What a reference picture does, told on hover. */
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

<div
  class="content desk"
  class:previewing
  style:--stuck={`${stuck}px`}
  id="panel"
  role="tabpanel"
  aria-labelledby={`tab-${shelf.current}`}
  data-state={jobs && draft ? "success" : failed ? "error" : "loading"}
>
  {#if !draft || !info}
    {@render unread()}
  {:else}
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
    {/if}

    <form class="order" hidden={previewing} bind:this={form} {onsubmit}>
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
      <textarea
        bind:this={words}
        bind:value={draft.instruction}
        rows="4"
        aria-label={still ? "どんな絵にするか" : "どんな動画にするか"}
        placeholder={still
          ? draft.first
            ? "絵をどう変えますか（日本語で書けます）"
            : "どんな絵にしますか（日本語で書けます）"
          : "どんな動画にしますか（日本語で書けます）"}
        {onkeydown}></textarea>

      <label class="switch">
        <input
          type="checkbox"
          role="switch"
          bind:checked={draft.edit}
          onchange={() => (problem = null)}
        />
        <span class="track" aria-hidden="true"></span>
        <span>prompt を直してから作る</span>
      </label>
      {#if draft.edit}
        <!-- made anew with the form: the caret, and a window open over the prompt, belong to
             the form they were opened for -->
        {#key draft}
          <PromptEditor
            bind:this={editor}
            bind:value={draft.prompt}
            wrote={draft.wrote}
            {still}
            {writing}
            problem={writeProblem}
            outdated={outdated(draft)}
            onwrite={askWrite}
            onstop={() => writer?.abort()}
            {onkeydown}
          />
        {/key}
      {/if}

      <div class="slots">
        <!-- one place for the two kinds: what a video begins with is what a still changes -->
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
        {#each draft.refs as pick, n (n)}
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
        {#if draft.refs.length < refsRoom(draft, info)}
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
        <!-- a still has the shape of the picture it changes -->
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
        <div class="go">
          {#if offered.length > 1}
            <label class="model">
              <span>モデル</span>
              {#if still}
                <select bind:value={draft.imageModel}>
                  {#each offered as name (name)}
                    <option value={name}>{name}</option>
                  {/each}
                </select>
              {:else}
                <select bind:value={draft.model}>
                  {#each offered as name (name)}
                    <option value={name}>{name}</option>
                  {/each}
                </select>
              {/if}
            </label>
          {/if}
          <button class="btn primary" type="submit" disabled={unwritten}>
            作る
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

      {#if problem}
        <p class="problem" role="alert">{problem}</p>
      {/if}
    </form>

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
            {#if opened?.depot_mark?.failure}
              <details>
                <summary>詳しく</summary>
                <p class="reason">{opened.depot_mark.failure}</p>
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

        {#if jobs.length > 0}
          <JobList
            bind:this={list}
            {jobs}
            {videos}
            {info}
            {now}
            playing={previewing ? onStage : null}
            onfrom={previewing ? (job) => player?.from(job.id) : undefined}
            onarrange={arrange}
            {ordering}
            onframe={useFrame}
            onuse={useStill}
            onagain={(job, model) => void again(job, model)}
            onwith={(job, models) => void makeWith(job, models)}
            onedit={edit}
            oncancel={(job) => void cancel(job)}
            ondelete={askDelete}
            ondiscard={(job) => void remove(job, false)}
            onforget={(job, n) => void forgetTake(job, n)}
            onsettle={askSettle}
            onchoose={useTake}
            onretake={(job, n) => void makeAgain(job, n)}
            onmove={askWhere}
          />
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

{#if question}
  <Modal title={question.title} onclose={closeQuestion}>
    <p class="confirm">{question.text}</p>
    <div class="actions">
      <button class="btn" type="button" data-autofocus onclick={closeQuestion}>
        やめる
      </button>
      <button class="btn danger" type="button" onclick={answerYes}>
        {question.yes}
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

  // One column on a narrow window: the form, then the videos. Two halves of the whole window
  // from 800px: the videos on the left, and the form on the right, where it stays in sight
  // while the videos scroll.
  .desk
    display: grid
    grid-template-columns: minmax(0, 1fr)
    gap: var(--sp-5)

  .shelf
    display: flex
    flex-direction: column
    gap: var(--sp-3)
    min-width: 0

  .order
    display: flex
    flex-direction: column
    gap: var(--sp-3)
    min-width: 0

    // a form that scrolls in itself keeps its parts as tall as they are
    > *
      flex-shrink: 0

    // it gives way to the stage while the videos are played one after the other
    &[hidden]
      display: none

  // Where the videos are played one after the other. --room is the most the picture is
  // high: the list stays in sight below it on a narrow window.
  .screen
    min-width: 0
    scroll-margin-top: calc(var(--header-h) + var(--sp-4))
    --room: 50dvh

  // On a narrow window that is high enough the stage stays under the header, and the list
  // scrolls below it.
  @media (max-width: 799.98px) and (min-height: 640px)
    .screen
      position: sticky
      top: var(--header-h)
      z-index: 2

  @media (min-width: 800px)
    .desk
      grid-template-columns: minmax(0, 1fr) minmax(0, 1fr)
      align-items: start
      max-width: none

    .screen
      grid-column: 2
      grid-row: 1
      position: sticky
      top: calc(var(--header-h) + var(--sp-5))
      --room: max(160px, calc(100dvh - var(--header-h) - 2 * var(--sp-5) - 140px))

      // what is said before anything is read
      > :global(.state), > :global(.state-wrap)
        grid-column: 1 / -1

    .shelf
      grid-column: 1
      grid-row: 1

    .order
      grid-column: 2
      grid-row: 1
      position: sticky
      // a form taller than the window scrolls by itself; the 4px around it keep the outline
      // of what is focused at its edges from being cut off
      top: calc(var(--header-h) + var(--sp-5) - 4px)
      max-height: calc(100dvh - var(--header-h) - 2 * var(--sp-5) + 8px)
      margin: -4px
      padding: 4px
      overflow-y: auto

  textarea
    width: 100%
    padding: var(--sp-3)
    border: 1px solid var(--c-border)
    border-radius: var(--radius-md)
    background: var(--c-surface-raised)
    color: var(--c-on-surface)
    font: inherit
    font-size: var(--fs-lg)
    line-height: 1.6
    resize: vertical

    &::placeholder
      color: var(--c-muted)

  // What chooses between the two ways to a video stands right under the words: off, the
  // words are all there is to write; on, the prompt shows below to be written and changed.
  .switch
    display: flex
    align-items: center
    gap: var(--sp-2)
    width: fit-content
    max-width: 100%
    font-size: var(--fs-sm)
    cursor: pointer

    input
      position: absolute
      opacity: 0
      pointer-events: none

    .track
      flex-shrink: 0
      position: relative
      width: 36px
      height: 20px
      border: 1px solid var(--c-border)
      border-radius: var(--radius-full)
      background: var(--c-surface-raised)

      &::after
        content: ""
        position: absolute
        top: 3px
        left: 3px
        width: 12px
        height: 12px
        border-radius: var(--radius-full)
        background: var(--c-muted)
        transition: transform 120ms

    input:checked + .track
      border-color: var(--c-accent)
      background: var(--c-accent-subtle)

      &::after
        background: var(--c-accent)
        transform: translateX(16px)

    input:focus-visible + .track
      outline: 2px solid var(--c-accent)
      outline-offset: 2px

  .slots
    display: grid
    grid-template-columns: repeat(auto-fill, minmax(132px, 1fr))
    gap: var(--sp-2)

  .options
    display: flex
    flex-wrap: wrap
    align-items: center
    gap: var(--sp-2) var(--sp-4)

  fieldset
    display: flex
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

  // What the form orders, a video or a still, stands above everything it changes below.
  // The two names say what is chosen between: the name of the group is for screen readers.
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
      padding: var(--sp-1) var(--sp-3)
      border: 1px solid var(--c-border)
      border-radius: var(--radius-full)
      font-size: var(--fs-sm)
      line-height: 1.6
      white-space: nowrap

    &:hover span
      background: var(--c-hover-1)

    input:checked + span
      border-color: var(--c-accent)
      background: var(--c-accent-subtle)

    input:focus-visible + span
      outline: 2px solid var(--c-accent)
      outline-offset: 2px

  // What makes the video: the model, when there is a choice, and the button. They stay
  // together at the right, on a row of their own when the row is full.
  .go
    display: flex
    align-items: center
    gap: var(--sp-4)
    min-width: 0
    max-width: 100%
    margin-left: auto

  // The model's name comes from the settings, so it is a select, which cuts a name that
  // is too long for the row.
  .model
    display: flex
    align-items: center
    gap: var(--sp-2)
    min-width: 0

    span
      flex-shrink: 0
      color: var(--c-muted)
      font-size: var(--fs-sm)

    select
      min-width: 0
      max-width: 100%
      padding: var(--sp-1) var(--sp-2)
      border: 1px solid var(--c-border)
      border-radius: var(--radius-sm)
      background: var(--c-surface-raised)
      color: var(--c-on-surface)
      font: inherit
      font-size: var(--fs-sm)
      line-height: 1.6
      text-overflow: ellipsis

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

  // Told where the list is being read, however far down that is.
  .list-problem
    position: sticky
    top: calc(var(--header-h) + var(--sp-2) + var(--stuck, 0px))
    z-index: 1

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

  // Another version of video-desk answers than the page was built for: there only while it does.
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

  // What became of writing the label's videos to the depot, and of making the depot's label R18
  // with the label: there only while there is something to tell.
  .export, .zoning
    display: flex
    flex-wrap: wrap
    align-items: center
    gap: 0 var(--sp-2)
    // brought into sight under the header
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

  // the sign stays beside the words, which wrap beside it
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
