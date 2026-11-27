<script lang="ts">
  import { tick } from "svelte";
  import type { HTMLButtonAttributes } from "svelte/elements";

  import type { Info, Job, Kind, Phrase, Take } from "./api";
  import { regain } from "./focus";
  import Icon from "./Icon.svelte";
  import Menu, { type MenuEntry } from "./Menu.svelte";
  import { gripName, moved } from "./order";
  import { phraseName } from "./phrases";
  import { menuOpener, middleClick } from "./press";
  import { phrasesHere, shelf } from "./shelf.svelte";
  import {
    byModel,
    choices,
    dropsJob,
    forgets,
    lastFrames,
    made as hasMade,
    onOffer,
    playsOnTurn,
    stoppable,
    takeFile,
    takeHint,
    takeLine,
    takeMenu,
    takeModel,
    takeName,
    tally,
    tookLine,
    twice,
    UNOFFERED,
    viewed,
    type TakeAction,
  } from "./takes";
  import {
    destinations,
    frameAt,
    frameCount,
    frameName,
    frameTime,
    kindName,
    lastFrameTime,
    madeWith,
    pictureName,
    placeName,
    status,
    thumbName,
    unfinished,
    when,
    type Place,
  } from "./view";

  let {
    job,
    info,
    now,
    usual,
    fps,
    number,
    grip,
    fixed = false,
    held = false,
    small = false,
    playing = false,
    ordering,
    onfrom,
    onframe,
    onuse,
    onagain,
    onwith,
    onedit,
    oncancel,
    ondelete,
    ondiscard,
    onforget,
    onsettle,
    onchoose,
    onretake,
    onmove,
    onfollow,
    onprocess,
  }: {
    job: Job;
    /** What the desk offers: the models a take can be added with. */
    info: Info;
    /** The time, in seconds since the epoch. */
    now: number;
    /** How long a take of this job made with the models of `made` usually takes to generate. */
    usual: (made: Pick<Take, "model" | "image_model">) => number | null;
    /** Frames per second of the video. */
    fps: number;
    /** Which of the videos an export joins this is, from 1; `null` for a job that is none of them. */
    number: number | null;
    /** What the grip does when it is taken or a key is pressed on it: the list owns the order. */
    grip: HTMLButtonAttributes;
    /** There is no other job to change places with. */
    fixed?: boolean;
    /** This is the row that is being dragged. */
    held?: boolean;
    /** A row is being dragged: every job is folded into its row, so that the places are near each other. */
    small?: boolean;
    /** This video is the one on the stage where the videos are played one after the other. */
    playing?: boolean;
    /** Play the videos one after the other from this one on. Given while they are being played. */
    onfrom?: () => void;
    /** What the form orders: a picture of the job can be sent to its places. */
    ordering: Kind;
    /** The frame the video shows was cut out, to be a picture of the next order. */
    onframe: (to: Place, file: File) => void;
    /** The still take `n` made is used next, as a picture of the next order. */
    onuse: (to: Place, n: number) => void;
    /** Make the same thing once more: the job gets another take, of the model named (that of the take on show), or of its own for a job from before there was a choice (`null`). */
    onagain: (model: string | null) => void;
    /** Make the same thing with the models named: the job gets a take of each. */
    onwith: (models: string[]) => void;
    /** Put the job's words back into the form. */
    onedit: () => void;
    /** Stop every take of the job that is not over. */
    oncancel: () => void;
    /** Delete the job, with every take of it: asked first. */
    ondelete: () => void;
    /** Delete the job of one take at once, without a question: its row was middle-clicked. */
    ondiscard: () => void;
    /** Delete take `n` at once: the job goes with its last take. */
    onforget: (n: number) => void;
    /** Settle on take `n`, which deletes every other take: asked first. */
    onsettle: (n: number) => void;
    /** Adopt take `n`: make it the job's video for now. */
    onchoose: (n: number) => void;
    /** Make take `n` again: the job gets another take, last, with its seed. */
    onretake: (n: number) => void;
    /** Put the job under another label. */
    onmove: () => void;
    /** The last frame of the take on show was cut out, to begin a video that goes on from it. */
    onfollow: (file: File) => void;
    /** A still that changes the last frame of the take on show with phrases, one step each, is ordered: answers why it was not taken, or `null`. Given where the desk makes stills. */
    onprocess?: (frame: File, texts: string[]) => Promise<string | null>;
  } = $props();

  /** The job was opened with its row. Every job begins folded, and is not opened by itself. */
  let open = $state(false);
  /** What the job holds is shown under its row: it is open, and no row is being dragged. */
  const shown = $derived(open && !small);
  /** The take the open card was turned to. A take that is made meanwhile does not take its place. */
  let viewing = $state<number | null>(null);

  /** Opens the job on the take it shows, or folds it into its row. A video that is folded stops. */
  function toggle() {
    open = !open;
    viewing = open ? job.take : null;
    if (!open) {
      video?.pause();
      cutting = false;
      processing = false;
      using = false;
      menu = null;
      models = null;
    }
  }

  const standing = $derived(status(job, now, usual(job)));
  /** The job has more takes than one: they are listed in the card, each with what is done to it. */
  const several = $derived(job.takes.length > 1);
  const count = $derived(tally(job));
  /** The take on show: the one the open card was turned to, and in the folded row the one the job shows. */
  const at = $derived(viewed(job, shown ? viewing : null));
  /** What the take on show made, if it made anything. */
  const atMade = $derived(hasMade(at));
  /** What the details say it was made with: the models of the take on show. */
  const with_ = $derived(
    madeWith(
      { ...job, model: at.model, image_model: at.image_model },
      !several,
    ),
  );
  /** The takes by their models, in the order the form offers them in: one group for a job of one model. */
  const groups = $derived(byModel(job, info));
  /** The name of the model of a take, among takes of several models: it tells them apart. */
  function modelName(take: Take): string | null {
    return groups.length > 1
      ? (groups.find((group) => group.takes.includes(take))?.name ?? null)
      : null;
  }
  /** Whether a take can be added with the model of `take`: the desk offers it still. */
  const offered = (take: Take) => onOffer(job, take, info);
  /** The take on show can be made once more with its model. */
  const atOffered = $derived(offered(at));
  /** The models the desk offers for what the job makes: with more than one, a take can be added with another. */
  const others = $derived(choices(job.kind, info));
  /** Every take of the job has come to its end. */
  const finished = $derived(!unfinished([job]));
  const still = $derived(job.kind === "still");
  /** The steps of a still, the first among them, each with its prompt and what the LLM said back: one for any other job. */
  const steps = $derived([
    { instruction: job.instruction, prompt: job.prompt, gist: job.gist },
    ...(job.steps ?? []),
  ]);
  /** What the steps of the take on show made on the way, where they are served from. */
  const midway = $derived(
    (at.midway ?? []).map(
      (_, k) => `/api/jobs/${job.id}/takes/${at.n}/midway/${k + 1}`,
    ),
  );
  /** Where what the take on show made is fetched from. */
  const made = $derived(takeFile(job, at.n));
  /** Where the still on show is saved from, and under which name: a job of one take saves it as it always did. */
  const saved = $derived(
    several
      ? { href: `${made}?download`, name: `${job.id}-${at.n}.png` }
      : { href: `/api/jobs/${job.id}/still?download`, name: `${job.id}.png` },
  );
  /** What the take on show says of itself, where the row does not say it already, and why it failed. */
  const aside = $derived.by(() => {
    if (!several || atMade) {
      return null;
    }
    const said = status({ ...at, kind: job.kind }, now, usual(at));
    const text = said.text === standing.text ? null : said;
    const reason = at.failure?.message ?? null;
    return text || reason ? { text, reason } : null;
  });
  /** Some take of the job was made: switching to one that was not keeps the room of what was made, so that nothing under it moves. */
  const anyMade = $derived(job.takes.some(hasMade));
  /** The shape of the still that was shown, width over height, to keep its room while a take without one is shown. */
  let stillShape = $state<number | null>(null);
  /** There is no take to stop: the operation keeps its place, unseen. */
  const canStop = $derived(stoppable(job));
  let stopper = $state<HTMLButtonElement>();

  // The stop goes out of sight once nothing is left to stop, and the browser lets go of the
  // focus it had: that goes on to the take on show, or the job's row.
  $effect(() => {
    if (!canStop && stopper && document.activeElement === stopper) {
      const card = stopper.closest<HTMLElement>(`#job-${job.id}`);
      regain(
        card?.querySelector<HTMLElement>(".takes input:checked"),
        card?.querySelector<HTMLElement>(":scope > .toggle"),
      );
    }
  });

  /** What a take is called in the list of takes. */
  function nameOf(take: Take): string {
    const said = status({ ...take, kind: job.kind }, now, usual(take)).text;
    return takeName(
      take,
      said || "出来た",
      take.n === job.using,
      modelName(take),
    );
  }

  /** Plays the video from its start. A browser that does not let it play leaves it as it is. */
  function fromStart() {
    if (video) {
      video.currentTime = 0;
      video.play().catch(() => undefined);
    }
  }

  /** Turns the open card to take `n`: a video that was made plays from its start. The frame or the still that was being used is let go. */
  async function turn(n: number) {
    viewing = n;
    cutting = false;
    using = false;
    const take = job.takes.find((one) => one.n === n);
    if (take && playsOnTurn(job, take)) {
      await tick();
      fromStart();
    }
  }

  /** A press on the take on show plays its video again from the start, unless it plays already: a double click goes on playing. */
  function again(take: Take) {
    if (take.n === at.n && playsOnTurn(job, take) && video?.paused) {
      fromStart();
    }
  }

  /** What a take pressed twice does (a double click, or Enter): one that was made is adopted, and what plays goes on playing; one that failed is made again. */
  function pressedTwice(take: Take) {
    const does = twice(job, take, offered(take));
    if (does === "adopt") {
      onchoose(take.n);
    } else if (does === "retake") {
      onretake(take.n);
    }
  }

  /** The menu of a take: which, and where its top left corner goes. */
  let menu = $state<{ n: number; x: number; y: number } | null>(null);
  /** The take of the open menu, as it is now. */
  const menuTake = $derived(
    job.takes.find((take) => take.n === menu?.n) ?? null,
  );
  /** Where the focus goes back to when the menu closes: the take it was opened from. */
  let back: HTMLElement | null = null;

  /** Opens the menu of take `n` under its pill, from the left edge of the pill. */
  function openMenu(n: number, pick: HTMLElement) {
    const rect = (pick.querySelector(".pill") ?? pick).getBoundingClientRect();
    back = pick.querySelector("input");
    models = null;
    menu = { n, x: rect.left, y: rect.bottom };
  }

  /** The menu of the models a take can be added with: where its top left corner goes. */
  let models = $state<{ x: number; y: number } | null>(null);
  /** What opens the menu of the models, where the focus goes back to as it closes. */
  let another = $state<HTMLButtonElement | undefined>();

  /** Opens the menu of the models under what opens it, from its left edge; closes it when it is open. */
  function toggleModels() {
    if (models) {
      models = null;
      return;
    }
    const rect = another?.getBoundingClientRect();
    menu = null;
    models = { x: rect?.left ?? 0, y: rect?.bottom ?? 0 };
  }

  function closeModels() {
    models = null;
    another?.focus();
  }

  /** The menu of the models: each that the desk offers for what the job makes, and below a line all of them, a take of each. */
  const modelItems = $derived<MenuEntry[]>([
    ...others.map((name) => ({ text: name, onselect: () => onwith([name]) })),
    { separator: true },
    { text: "全部のモデルで作る", onselect: () => onwith(others) },
  ]);

  function closeMenu() {
    menu = null;
    back?.focus();
  }

  // the take of an open menu went: the menu closes as it would on Escape
  $effect(() => {
    if (menu && !menuTake) {
      closeMenu();
    }
  });

  function act(action: TakeAction, take: Take) {
    if (action === "adopt") {
      onchoose(take.n);
    } else if (action === "settle") {
      onsettle(take.n);
    } else if (action === "retake") {
      onretake(take.n);
    } else {
      forget(take.n);
    }
  }

  /** Deletes take `n` at once. The last take goes with its job, as a middle click on the row of a job of one take deletes it. */
  function forget(n: number) {
    if (job.takes.length === 1) {
      ondiscard();
    } else {
      onforget(n);
    }
  }

  function menuItems(take: Take): MenuEntry[] {
    return takeMenu(job, take, offered(take)).map((entry) =>
      "separator" in entry
        ? entry
        : {
            text: entry.text,
            note: entry.note,
            disabled: entry.disabled,
            onselect: () => act(entry.action, take),
          },
    );
  }
  /** What the still is used as next is being chosen. */
  let using = $state(false);
  let uses = $state<HTMLElement | undefined>();

  /** Opens what the still can be used as next, or closes it. Its choices stand before what opens them: the focus goes on to the first. */
  async function toggleUse() {
    using = !using;
    if (using) {
      await tick();
      uses?.querySelector("button")?.focus();
    }
  }
  /** Where the pictures of the next order can be sent: the places of the form as it is now. */
  const places = $derived(destinations(ordering));
  const pictures = $derived([
    ...(["base", "first", "last"] as const).flatMap((field) => {
      const picture = job.pictures[field];
      return picture ? [{ label: pictureName(field), file: picture.file }] : [];
    }),
    ...job.pictures.refs.map((picture, n) => ({
      label: `設定画 ${n + 1}`,
      file: picture.file,
    })),
  ]);

  let video = $state<HTMLVideoElement | undefined>();
  let cutting = $state(false);
  let time = $state(0);
  let duration = $state(0);
  const total = $derived(frameCount(duration, fps));
  const frame = $derived(frameAt(time, fps, total));

  /** Stops the video on `to` (a frame, from 1). The seek also loads the frame when only the header was read. */
  function show(to: number) {
    if (video) {
      video.pause();
      video.currentTime = frameTime(Math.min(Math.max(to, 1), total), fps);
    }
  }

  async function toggleCut() {
    cutting = !cutting;
    if (cutting) {
      processing = false;
      // where the last frames were laid side by side, the player comes back first
      await tick();
      show(frame);
    }
  }

  /** Resolves once the frame the video stopped on is there to be drawn. */
  function settled(element: HTMLVideoElement): Promise<void> {
    const there = () => !element.seeking && element.readyState >= 2;
    if (there()) {
      return Promise.resolve();
    }
    return new Promise((resolve) => {
      const events = ["seeked", "loadeddata", "canplay"];
      const check = () => {
        if (there()) {
          events.forEach((name) => element.removeEventListener(name, check));
          resolve();
        }
      };
      events.forEach((name) => element.addEventListener(name, check));
    });
  }

  /** Draws the picture `element` stands on as a PNG called `name`, at the size the video was made in: `null` where nothing could be drawn. */
  function drawn(
    element: HTMLVideoElement,
    name: string,
  ): Promise<File | null> {
    const canvas = document.createElement("canvas");
    canvas.width = element.videoWidth;
    canvas.height = element.videoHeight;
    canvas.getContext("2d")?.drawImage(element, 0, 0);
    return new Promise((resolve) =>
      canvas.toBlob(
        (blob) =>
          resolve(blob ? new File([blob], name, { type: "image/png" }) : null),
        "image/png",
      ),
    );
  }

  /** Cuts the frame on screen out as a PNG, at the size the video was made in. */
  async function cut(to: Place) {
    if (!video) {
      return;
    }
    video.pause();
    await settled(video);
    const file = await drawn(video, frameName(job.id, frame));
    if (file) {
      onframe(to, file);
    }
  }

  /** The takes whose last frames can be laid side by side: those of a video that were made. */
  const frames = $derived(lastFrames(job, info));
  /** Two takes or more were made: their last frames can be compared. */
  const comparable = $derived(frames.length > 1);
  /** The last frames are laid side by side in the place of the player, unless a frame is being cut out of the take on show. */
  const grid = $derived(shown && comparable && shelf.lastFrames && !cutting);
  /** The videos of the last frames, by the numbers of their takes. */
  const tiles = $state<Record<number, HTMLVideoElement | null>>({});

  /** Sends `element` to its last frame, once its length is known; it stays there, stopped. */
  function toEnd(element: HTMLVideoElement) {
    const end = lastFrameTime(element.duration, fps);
    if (end !== null && element.currentTime !== end) {
      element.pause();
      element.currentTime = end;
    }
  }

  /** Resolves once the length of `element` is known. */
  function measured(element: HTMLVideoElement): Promise<void> {
    if (lastFrameTime(element.duration, fps) !== null) {
      return Promise.resolve();
    }
    return new Promise((resolve) => {
      const events = ["loadedmetadata", "durationchange"];
      const check = () => {
        if (lastFrameTime(element.duration, fps) !== null) {
          events.forEach((name) => element.removeEventListener(name, check));
          resolve();
        }
      };
      events.forEach((name) => element.addEventListener(name, check));
    });
  }

  /** Cuts the last frame of the take on show out: from its last frame among the others, or from the player. */
  async function lastFrame(): Promise<File | null> {
    const source = grid ? tiles[at.n] : video;
    if (!source) {
      return null;
    }
    await measured(source);
    toEnd(source);
    await settled(source);
    const last = frameCount(source.duration, fps);
    return drawn(source, frameName(job.id, last));
  }

  /** The last frame of the take on show begins a video that goes on from it. */
  async function follow() {
    const file = await lastFrame();
    if (file) {
      onfollow(file);
    }
  }

  /** The panel under the video that changes its last frame with phrases is open. */
  let processing = $state(false);
  /** The phrases chosen in it, in the order they are made one after the other: the steps of the still. */
  let picked = $state<Phrase[]>([]);
  /** Its order is on its way. */
  let sending = $state(false);
  /** Why its order was not taken. */
  let unsent = $state<string | null>(null);
  let processBox = $state<HTMLElement | undefined>();
  let processButton = $state<HTMLButtonElement | undefined>();
  /** The phrases of the label of the open tab: the job's, which is listed under it. */
  const phrases = $derived(phrasesHere());

  /** Opens the panel, with nothing chosen, and puts the focus in it; or closes it. */
  async function toggleProcess() {
    processing = !processing;
    if (!processing) {
      return;
    }
    cutting = false;
    picked = [];
    unsent = null;
    await tick();
    (
      processBox?.querySelector<HTMLElement>("button:enabled") ?? processBox
    )?.focus();
  }

  /** A button of the panel's list of steps: `what` of the step at `n` (from 0). */
  const stepButton = (n: number, what: "up" | "down" | "off") =>
    processBox?.querySelector<HTMLButtonElement>(
      `[data-step="${n}"][data-do="${what}"]`,
    ) ?? null;

  /** Puts the step at `n` one place up or down; the focus goes along with it. */
  async function moveStep(n: number, by: -1 | 1) {
    picked = moved(picked, n, n + by);
    await tick();
    const same = stepButton(n + by, by < 0 ? "up" : "down");
    (same?.disabled
      ? stepButton(n + by, by < 0 ? "down" : "up")
      : same
    )?.focus();
  }

  /** Takes the step at `n` off; the focus goes to the one that took its place, the one before it, or the first phrase. */
  async function dropStep(n: number) {
    picked = picked.filter((_, at) => at !== n);
    await tick();
    (
      stepButton(n, "off") ??
      stepButton(n - 1, "off") ??
      processBox?.querySelector<HTMLElement>("button:enabled")
    )?.focus();
  }

  /** Orders the still of the last frame of the take on show, with the chosen phrases as its steps. Taken, the panel closes and its button has the focus. */
  async function process() {
    if (!onprocess || picked.length === 0 || sending) {
      return;
    }
    sending = true;
    unsent = null;
    try {
      const frame = await lastFrame();
      const why = frame
        ? await onprocess(
            frame,
            picked.map((phrase) => phrase.text),
          )
        : "最後のコマを取り出せませんでした";
      if (why === null) {
        processing = false;
        await tick();
        processButton?.focus();
      } else {
        unsent = why;
      }
    } finally {
      sending = false;
    }
  }

  /** Lays the last frames side by side in the place of the player of every card, or gives the player its place back. */
  function toggleFrames() {
    shelf.lastFrames = !shelf.lastFrames;
  }
</script>

<li
  class="job"
  class:open={shown}
  class:held
  class:playing
  id={`job-${job.id}`}
  data-phase={job.phase}
>
  <div class="rail">
    <button
      class="grip"
      type="button"
      data-grip={job.id}
      aria-label={gripName(number)}
      title={fixed ? undefined : "つかんで動かす（上下の矢印キーでも動きます）"}
      disabled={fixed}
      {...grip}
    >
      <span class="face">
        {#if number !== null}
          <span class="number">{number}</span>
        {/if}
        <Icon name="grip-vertical" />
      </span>
    </button>
  </div>

  <!-- The row opens the job and folds it: all of it but the grip and the marks is this
       button, which lies under the words and the picture. It is called by what the job makes
       and by what the row says. The middle button deletes a job of one take at once; the grip
       and the buttons among the marks are not the row. -->
  <button
    class="toggle"
    type="button"
    aria-expanded={shown}
    aria-labelledby={count
      ? `kind-${job.id} line-${job.id} count-${job.id}`
      : `kind-${job.id} line-${job.id}`}
    title={dropsJob(job) ? "中クリックで削除" : undefined}
    onclick={toggle}
    use:middleClick={() => {
      if (dropsJob(job)) {
        ondiscard();
      }
    }}
  ></button>
  <span class="kind">
    {#if !shown}
      <Icon name={still ? "image" : "film"} />
    {/if}
    <span class="hidden" id={`kind-${job.id}`}>{kindName(job.kind)}</span>
  </span>
  <div class="line" id={`line-${job.id}`}>
    {#if standing.text}
      <p
        class="state-line"
        class:danger={standing.tone === "danger"}
        class:busy={standing.tone === "busy"}
        role="status"
      >
        {#if standing.tone === "busy"}
          <span class="spinner" aria-hidden="true"></span>
        {:else if standing.tone === "danger"}
          <Icon name="alert-triangle" />
        {/if}
        <span>{standing.text}</span>
      </p>
    {/if}
    {#if steps.length === 1}
      <p class="words">{job.instruction}</p>
      {#if shown && !finished && job.gist}
        <p class="gist">{job.gist}</p>
      {/if}
    {:else if shown}
      <!-- a still of steps, open: every step, by its number -->
      <ol class="words steps">
        {#each steps as step, k (k)}
          <li>{step.instruction || "（設定画だけ）"}</li>
        {/each}
      </ol>
    {:else}
      <p class="words stepped">
        <span class="first">{job.instruction}</span>
        <span class="more">（ほか {steps.length - 1} 段）</span>
      </p>
    {/if}
  </div>
  <div class="marks">
    {#if onfrom && number !== null}
      <button
        class="sign from"
        type="button"
        aria-label="この動画から再生する"
        title="この動画から再生する"
        aria-current={playing ? "true" : undefined}
        onclick={onfrom}
      >
        <Icon name={playing ? "play-filled" : "play"} />
      </button>
    {/if}
    {#if count}
      <span class="count" title={count.name}>
        <!-- the row says nothing of a take under way that it does not show -->
        {#if !finished && !standing.text}
          <span class="spinner" aria-hidden="true"></span>
        {/if}
        <span class="tally" aria-hidden="true">{count.text}</span>
        <span class="hidden" id={`count-${job.id}`}>{count.name}</span>
      </span>
    {/if}
    <span class="chevron" aria-hidden="true">
      <Icon name={shown ? "chevron-up" : "chevron-down"} />
    </span>
  </div>

  {#if grid}
    <!-- the last frames of the takes that were made, in the place of the player: each whole,
         with its number on it. They are pressed as the pills are, and show the same take. -->
    <div class="frames" role="group" aria-label="最後のコマ">
      {#each frames as take (take.n)}
        {@const name = nameOf(take)}
        {@const model = modelName(take)}
        <label
          class="tile"
          title={`${name}（${takeHint(take, offered(take))}）`}
          ondblclick={() => pressedTwice(take)}
          use:menuOpener={(pick) => openMenu(take.n, pick)}
        >
          <input
            type="radio"
            name={`frame-${job.id}`}
            value={take.n}
            checked={take.n === at.n}
            aria-label={`最後のコマ・${name}`}
            onchange={() => void turn(take.n)}
            onkeydown={(event) => {
              if (event.key === "Enter") {
                event.preventDefault();
                pressedTwice(take);
              }
            }}
          />
          <video
            class={job.shape}
            src={takeFile(job, take.n)}
            preload="metadata"
            muted
            playsinline
            bind:this={tiles[take.n]}
            onloadedmetadata={(event) => toEnd(event.currentTarget)}
            ondurationchange={(event) => toEnd(event.currentTarget)}
          ></video>
          <span class="tag" aria-hidden="true">
            <span class="n" class:adopted={take.n === job.using}>{take.n}</span>
            {#if model}
              <span class="model">{model}</span>
            {/if}
          </span>
        </label>
      {/each}
    </div>
  {:else if atMade && still}
    {#if shown}
      <a class="still" href={made} target="_blank" rel="noreferrer">
        <img
          src={made}
          alt="出来た静止画（別の窓で開く）"
          loading="lazy"
          onload={(event) => {
            const { naturalWidth, naturalHeight } =
              event.currentTarget as HTMLImageElement;
            stillShape =
              naturalHeight > 0 ? naturalWidth / naturalHeight : null;
          }}
        />
      </a>
      {#if using}
        <div
          class="cut"
          role="group"
          aria-label="この静止画を次に使う"
          bind:this={uses}
        >
          <span class="ends">
            {#each places as place (place)}
              <button
                class="btn"
                type="button"
                onclick={() => onuse(place, at.n)}
              >
                {placeName(place, ordering)}
              </button>
            {/each}
          </span>
        </div>
      {/if}
    {:else}
      <img class="thumb" src={made} alt="" loading="lazy" />
    {/if}
  {:else if atMade}
    <!-- one video, the small picture of the folded row or the player of the open job: it
         keeps where it was as the job is opened and folded. Played once, it stops at its last
         frame: the end of a video is what is looked at most -->
    <!-- svelte-ignore a11y_media_has_caption -->
    <video
      class={[job.shape, !shown && "thumb"]}
      src={made}
      controls={shown}
      playsinline
      preload="metadata"
      bind:this={video}
      bind:currentTime={time}
      bind:duration
    ></video>
    {#if cutting && shown}
      <div class="cut" role="group" aria-label="コマを切り出す">
        <button
          class="icon-btn"
          type="button"
          aria-label="前のコマ"
          title="前のコマ"
          disabled={frame <= 1}
          onclick={() => show(frame - 1)}
        >
          <Icon name="chevron-left" />
        </button>
        <output class="at" aria-label="コマ">{frame} / {total}</output>
        <button
          class="icon-btn"
          type="button"
          aria-label="次のコマ"
          title="次のコマ"
          disabled={frame >= total}
          onclick={() => show(frame + 1)}
        >
          <Icon name="chevron-right" />
        </button>
        <span class="ends">
          {#each places as place (place)}
            <button class="btn" type="button" onclick={() => void cut(place)}>
              {placeName(place, ordering)}
            </button>
          {/each}
        </span>
      </div>
    {/if}
  {:else if shown && (aside || (anyMade && several))}
    <!-- where a take that made nothing is shown in the room of what the others made: the
         takes and the operations under it stay where they are -->
    <div
      class={[
        "aside",
        anyMade && several && (still ? "room" : ["room", job.shape]),
      ]}
      style:aspect-ratio={anyMade && several && still && stillShape !== null
        ? `${stillShape}`
        : undefined}
    >
      {#if aside?.text}
        <p
          class="state-line"
          class:danger={aside.text.tone === "danger"}
          class:busy={aside.text.tone === "busy"}
          role="status"
        >
          {#if aside.text.tone === "busy"}
            <span class="spinner" aria-hidden="true"></span>
          {:else if aside.text.tone === "danger"}
            <Icon name="alert-triangle" />
          {/if}
          <span>{aside.text.text}</span>
        </p>
      {/if}
      {#if aside?.reason}
        <details>
          <summary>理由</summary>
          <p class="reason">{aside.reason}</p>
        </details>
      {/if}
    </div>
  {/if}

  {#if processing && shown && atMade && !still && onprocess}
    <!-- phrases alone: there is nowhere to write words -->
    <div
      class="process"
      role="group"
      aria-label="最後のコマを加工"
      tabindex="-1"
      bind:this={processBox}
    >
      {#if phrases.length === 0}
        <p class="none">
          このラベルには頻出命令がありません。静止画の頼む欄の行のメニューから登録できます。
        </p>
      {:else}
        <span class="offered">
          {#each phrases as phrase (phrase.id)}
            <button
              class="btn"
              type="button"
              title={phrase.text}
              disabled={picked.length >= info.max_steps}
              onclick={() => (picked = [...picked, phrase])}
            >
              {phraseName(phrase)}
            </button>
          {/each}
        </span>
        {#if picked.length > 0}
          <ol class="picked" aria-label="加工の段">
            {#each picked as phrase, n (n)}
              <li>
                <span class="n" aria-hidden="true">{n + 1}</span>
                <span class="name" title={phrase.text}
                  >{phraseName(phrase)}</span
                >
                <button
                  class="icon-btn"
                  type="button"
                  data-step={n}
                  data-do="up"
                  aria-label={`${n + 1} 段目を上へ`}
                  title="上へ"
                  disabled={n === 0}
                  onclick={() => void moveStep(n, -1)}
                >
                  <Icon name="chevron-up" />
                </button>
                <button
                  class="icon-btn"
                  type="button"
                  data-step={n}
                  data-do="down"
                  aria-label={`${n + 1} 段目を下へ`}
                  title="下へ"
                  disabled={n === picked.length - 1}
                  onclick={() => void moveStep(n, 1)}
                >
                  <Icon name="chevron-down" />
                </button>
                <button
                  class="icon-btn"
                  type="button"
                  data-step={n}
                  data-do="off"
                  aria-label={`${n + 1} 段目を外す`}
                  title="外す"
                  onclick={() => void dropStep(n)}
                >
                  <Icon name="x" />
                </button>
              </li>
            {/each}
          </ol>
        {/if}
      {/if}
      {#if unsent}
        <p class="unsent" role="alert">
          <Icon name="alert-triangle" />
          <span>{unsent}</span>
        </p>
      {/if}
      <span class="send">
        <button
          class="btn"
          type="button"
          disabled={picked.length === 0 || sending}
          onclick={() => void process()}
        >
          作る
        </button>
      </span>
    </div>
  {/if}

  {#if shown}
    <div class="body">
      <div class="foot">
        <span class="meta">
          {when(job.created_unix, new Date(now * 1000))}・{still
            ? "静止画"
            : `${job.seconds} 秒`}
        </span>
        {#each pictures as picture (picture.file)}
          <img
            class="used"
            src={`/api/jobs/${job.id}/pictures/${thumbName(picture.file)}`}
            alt={picture.label}
            title={picture.label}
          />
        {/each}
        <!-- the same operations in the same places, whatever the takes are: one that cannot
             be used now keeps its place -->
        <span class="actions">
          <button
            class="icon-btn"
            class:unseen={!canStop}
            bind:this={stopper}
            type="button"
            aria-label="止める"
            title="止める"
            onclick={oncancel}
          >
            <Icon name="square" />
          </button>
          <button
            class="icon-btn"
            type="button"
            aria-label="ラベルを移す"
            title="ラベルを移す"
            onclick={onmove}
          >
            <Icon name="tag" />
          </button>
          {#if still}
            <button
              class="icon-btn"
              type="button"
              aria-label="次に使う"
              title={atMade ? "次に使う" : "次に使う（出来た候補で使えます）"}
              aria-expanded={using}
              disabled={!atMade}
              onclick={() => void toggleUse()}
            >
              <Icon name="corner-up-right" />
            </button>
            <a
              class="icon-btn"
              href={atMade ? saved.href : undefined}
              download={atMade ? saved.name : undefined}
              aria-disabled={atMade ? undefined : "true"}
              aria-label="保存する"
              title={atMade ? "保存する" : "保存する（出来た候補で使えます）"}
            >
              <Icon name="download" />
            </a>
          {:else}
            <button
              class="icon-btn"
              type="button"
              aria-label="コマを切り出す"
              title={atMade
                ? "コマを切り出す"
                : "コマを切り出す（出来た候補で使えます）"}
              aria-expanded={cutting}
              disabled={!atMade}
              onclick={() => void toggleCut()}
            >
              <Icon name="scissors" />
            </button>
          {/if}
          <!-- a still of the last frame of the take on show, changed with phrases: where the
               desk makes stills -->
          {#if !still && onprocess}
            <button
              class="icon-btn"
              type="button"
              aria-label="最後のコマを加工"
              title={atMade
                ? "最後のコマを加工（頻出命令で静止画にします）"
                : "最後のコマを加工（出来た候補で使えます）"}
              aria-expanded={processing}
              disabled={!atMade}
              bind:this={processButton}
              onclick={() => void toggleProcess()}
            >
              <Icon name="wand" />
            </button>
          {/if}
          <!-- a video that goes on from the last frame of the take on show -->
          {#if !still}
            <button
              class="icon-btn"
              type="button"
              aria-label="続きを作成"
              title={atMade
                ? "続きを作成"
                : "続きを作成（出来た候補で使えます）"}
              disabled={!atMade}
              onclick={() => void follow()}
            >
              <Icon name="skip-forward" />
            </button>
          {/if}
          <!-- with the model of the take on show; one the desk no longer offers keeps the
               place, and says why -->
          <button
            class="icon-btn"
            type="button"
            aria-label="同じ内容でもう一度作る"
            title={atOffered
              ? "同じ内容でもう一度作る"
              : `同じ内容でもう一度作る（${UNOFFERED}）`}
            disabled={!atOffered}
            onclick={() => onagain(takeModel(job, at)?.name ?? null)}
          >
            <Icon name="refresh-cw" />
          </button>
          {#if others.length > 1}
            <button
              class="icon-btn"
              type="button"
              aria-label="別のモデルで作る"
              title="別のモデルで作る"
              aria-haspopup="menu"
              aria-expanded={models !== null}
              bind:this={another}
              onclick={toggleModels}
            >
              <Icon name="layers" />
            </button>
          {/if}
          <button
            class="icon-btn"
            type="button"
            aria-label="直して作る"
            title="直して作る"
            onclick={onedit}
          >
            <Icon name="pencil" />
          </button>
          <button
            class="icon-btn danger"
            type="button"
            aria-label="消す"
            title="消す"
            onclick={ondelete}
          >
            <Icon name="trash" />
          </button>
        </span>
      </div>

      {#snippet pick(take: Take)}
        {@const name = nameOf(take)}
        <label
          class="pick"
          class:stopping={take.stopping}
          title={`${name}（${takeHint(take, offered(take))}）`}
          ondblclick={() => pressedTwice(take)}
          use:middleClick={() => {
            if (forgets(take)) {
              forget(take.n);
            }
          }}
          use:menuOpener={(pick) => openMenu(take.n, pick)}
        >
          <input
            type="radio"
            name={`take-${job.id}`}
            value={take.n}
            checked={take.n === at.n}
            aria-label={name}
            onclick={() => again(take)}
            onchange={() => void turn(take.n)}
            onkeydown={(event) => {
              if (event.key === "Enter") {
                event.preventDefault();
                pressedTwice(take);
              }
            }}
          />
          <span class="pill">
            <span class="n" class:adopted={take.n === job.using}>{take.n}</span>
            {#if take.phase === "waiting" || take.phase === "generating"}
              <span class="spinner" aria-hidden="true"></span>
            {:else if take.phase === "queued" || take.phase === "writing"}
              <span class="sign-of muted"><Icon name="clock" /></span>
            {:else if take.phase === "failed"}
              <span class="sign-of danger"><Icon name="alert-triangle" /></span>
            {:else if take.phase === "cancelled"}
              <span class="sign-of muted"><Icon name="ban" /></span>
            {/if}
          </span>
        </label>
      {/snippet}

      <!-- the takes, however many: pressed, one is shown, and played; pressed twice, one that
           was made is adopted, and one that failed or was stopped is made again; its menu holds
           the rest. Under the operations, so that a take that is added moves none of them.
           The takes go by model, in the order the form offers the models in: each model is
           named before its first take, which it never wraps away from, and its takes go on a
           line of their own while they fit. Among several models, what the name says each
           take's name says as well. At the right end of their row, on a video, what lays
           their last frames side by side: it keeps its place until two were made. -->
      <div class="takes-row">
        <div class="takes grouped" role="group" aria-label="候補">
          {#each groups as group (group.key)}
            {@const [first, ...rest] = group.takes}
            <span class="group">
              <span class="lead">
                <span class="model" title={group.name} aria-hidden="true"
                  >{group.name}</span
                >
                {@render pick(first)}
              </span>
              {#each rest as take (take.n)}
                {@render pick(take)}
              {/each}
            </span>
          {/each}
        </div>
        {#if !still}
          <button
            class="icon-btn frames-on"
            type="button"
            aria-label="最後のコマを並べる"
            title={comparable
              ? "最後のコマを並べる"
              : "最後のコマを並べる（出来た候補が 2 本で使えます）"}
            aria-pressed={comparable && shelf.lastFrames}
            disabled={!comparable}
            onclick={toggleFrames}
          >
            <Icon name="layout-grid" />
          </button>
        {/if}
      </div>

      {#if job.failure || job.prompt || job.gist || with_ || several}
        <details>
          <summary>詳しく</summary>
          {#if job.failure && !several}
            <p class="reason">{job.failure.message}</p>
          {/if}
          {#if steps.length > 1}
            {#each steps as step, k (k)}
              <p class="said">
                {k + 1} 行目{step.gist ? `：${step.gist}` : ""}
              </p>
              {#if step.prompt}
                <pre>{step.prompt}</pre>
              {/if}
            {/each}
            {#if midway.length > 0}
              <!-- what the take on show made on its way: each opens in a window of its own -->
              <div class="midway">
                {#each midway as url, k (url)}
                  <a href={url} target="_blank" rel="noopener">
                    <img src={url} alt={`${k + 1} 行目で出来た絵`} />
                  </a>
                {/each}
              </div>
            {/if}
          {:else}
            {#if finished && job.gist}
              <p class="said">{job.gist}</p>
            {/if}
            {#if job.prompt}
              <pre>{job.prompt}</pre>
            {/if}
          {/if}
          {#if several}
            <!-- lines, not a list: the card is an item of the list of jobs -->
            <div class="lines">
              {#each job.takes as take (take.n)}
                <p class="meta">{takeLine(take, modelName(take))}</p>
              {/each}
            </div>
          {:else if tookLine(at)}
            <p class="lines meta">{tookLine(at)}</p>
          {/if}
          {#if with_}
            <p class="lines meta made">{with_}</p>
          {/if}
        </details>
      {/if}
    </div>
  {/if}

  {#if menu && menuTake && shown}
    <Menu
      label={`候補 ${menuTake.n}`}
      x={menu.x}
      y={menu.y}
      items={menuItems(menuTake)}
      onclose={closeMenu}
    />
  {/if}
  {#if models && shown}
    <Menu
      label="別のモデルで作る"
      x={models.x}
      y={models.y}
      items={modelItems}
      onclose={closeModels}
    />
  {/if}
</li>

<style lang="sass">
  // A job is folded into one row: the grip at its left edge, then a small picture, the mark
  // of what it makes, what it says and its marks. Open, what it holds lies under the row: the
  // video or the still, the frame that is cut out, and the foot with the takes under it. The
  // grip runs down the whole of the left edge.
  .job
    display: grid
    grid-template-columns: 36px auto auto minmax(0, 1fr) auto
    // the row is 64px high with the border, folded or open
    grid-template-rows: minmax(62px, auto) auto auto auto
    border: 1px solid var(--c-border)
    border-radius: var(--radius-md)
    background: var(--c-surface-raised)
    overflow: hidden
    // a job that is brought into view is not left under the header, nor under a stage that
    // stays in sight above the list (--stuck)
    scroll-margin: calc(var(--header-h) + var(--stuck, 0px) + var(--sp-3)) 0 var(--sp-3)

    &.held
      border-color: var(--c-accent)
      background: var(--c-accent-subtle)

    // the video that is on the stage where the videos are played one after the other
    &.playing
      border-color: var(--c-accent)

  .rail
    display: flex
    flex-direction: column
    grid-area: 1 / 1 / -1 / 2

    // the line between the rail and the rest belongs to the grip, which is 36px wide
    > button
      border: none
      border-right: 1px solid var(--c-border)

  // What the grip shows stands in the middle of the row, and stays there as the job opens.
  .grip
    display: flex
    flex: 1
    flex-direction: column
    align-items: center
    padding: 0
    background: transparent
    color: var(--c-muted)
    cursor: grab
    // a finger on the grip moves the job, not the page
    touch-action: none
    user-select: none

    &:hover:not(:disabled)
      background: var(--c-hover-1)

    &:focus-visible
      outline-offset: -2px

    &:disabled
      cursor: default

      :global(.icon)
        opacity: 0.5

  .face
    display: flex
    flex-direction: column
    align-items: center
    justify-content: center
    gap: var(--sp-1)
    height: 62px

  .held .grip
    cursor: grabbing

  .number
    color: var(--c-on-surface)
    font-size: var(--fs-xs)
    font-variant-numeric: tabular-nums
    line-height: 1.4

  // The row itself, under what it says and its small picture: pressed anywhere but on the
  // grip and the marks, it opens the job or folds it.
  .toggle
    grid-area: 1 / 2 / 2 / -1
    padding: 0
    border: none
    background: transparent
    cursor: pointer

    &:hover
      background: var(--c-hover-1)

    &:focus-visible
      outline-offset: -2px

  // What lies over the row lets a press through to it.
  .thumb, .kind, .line
    pointer-events: none

  // What the job makes, told by the shape alone: a strip of film for a video, a picture for a
  // still. It stands right of the small picture, or of the grip where there is none, in every
  // folded row; an open card tells it by what it holds.
  .kind
    display: flex
    grid-area: 1 / 3 / 2 / 4
    align-self: center
    margin-left: var(--sp-2)
    color: var(--c-on-surface)
    font-size: var(--fs-md)

  .open .kind
    margin-left: 0

  // Where the job stands and what it was ordered with: a line each, cut short, while it is
  // folded; all of the words once it is open.
  .line
    display: flex
    flex-direction: column
    grid-area: 1 / 4 / 2 / 5
    align-self: center
    min-width: 0
    padding: var(--sp-2) var(--sp-3)

  .open .line
    gap: var(--sp-1)

  .job:not(.open)
    .words, .state-line span
      overflow: hidden
      text-overflow: ellipsis
      white-space: nowrap

    .state-line span
      min-width: 0

  // The marks at the end of the row, and the chevron that tells whether the job is open.
  // They stand in the middle of the folded row, and stay there as the job opens.
  .marks
    display: flex
    align-items: center
    grid-area: 1 / 5 / 2 / 6
    align-self: start
    margin: 13px var(--sp-1) 0 0
    pointer-events: none

    > button
      pointer-events: auto

  .sign, .chevron
    display: flex
    flex-shrink: 0
    align-items: center
    justify-content: center
    width: 36px
    height: 36px

  .sign
    padding: 0
    border: none
    border-radius: var(--radius-sm)
    background: transparent
    cursor: pointer

    &:hover
      background: var(--c-hover-1)

    &:focus-visible
      outline-offset: -2px

  .chevron
    color: var(--c-muted)

  // How many takes a job of several has, and how many of them were made.
  .count
    display: flex
    align-items: center
    gap: var(--sp-1)
    padding: 0 var(--sp-2)
    border: 1px solid var(--c-border)
    border-radius: var(--radius-full)
    color: var(--c-muted)
    font-size: var(--fs-xs)
    font-variant-numeric: tabular-nums
    line-height: 1.5
    white-space: nowrap

    .spinner
      width: 10px
      height: 10px
      margin: 0

  // Said to a screen reader, not shown.
  .hidden
    position: absolute
    width: 1px
    height: 1px
    overflow: hidden
    clip-path: inset(50%)
    white-space: nowrap

  // Plays the videos one after the other from this one on. The one that is on the stage is
  // told by the filled icon; it has the accent as well.
  .from
    color: var(--c-muted)

    &[aria-current]
      color: var(--c-accent)

  // The small picture of a folded row: the first frame of the video, or the still.
  .thumb
    grid-area: 1 / 2 / 2 / 3
    align-self: center
    width: auto
    max-width: 82px
    height: 46px
    margin-left: var(--sp-2)
    border-radius: var(--radius-sm)
    background: #000
    object-fit: cover

  // A narrow row keeps its room for the words.
  @media (max-width: 359.98px)
    .thumb
      display: none

  video:not(.thumb), .still, .aside, .frames
    grid-area: 2 / 2 / 3 / -1

  video
    display: block

    &:not(.thumb)
      width: 100%
      max-height: 70vh
      background: #000

    &.wide
      aspect-ratio: 16 / 9

    &.tall
      aspect-ratio: 9 / 16

    &.square
      aspect-ratio: 1

  // The still a job made: all of it, in the shape it has, as wide as the job. It opens in a
  // window of its own at its full size.
  .still
    display: block
    background: #000

    img
      display: block
      width: 100%
      max-height: 70vh
      object-fit: contain

    &:focus-visible
      outline-offset: -2px

  // the phrases to choose from, the steps chosen, and 作る
  .process
    display: flex
    flex-direction: column
    grid-area: 3 / 2 / 4 / -1
    gap: var(--sp-2)
    padding: var(--sp-2) var(--sp-3)
    border-bottom: 1px solid var(--c-border)

    &:focus-visible
      outline-offset: -2px

    .none
      color: var(--c-muted)
      font-size: var(--fs-sm)

    .offered
      display: flex
      flex-wrap: wrap
      gap: var(--sp-1)

      .btn
        max-width: 100%
        overflow-wrap: anywhere
        text-align: left

    .picked
      display: flex
      flex-direction: column
      gap: var(--sp-1)
      margin: 0
      padding: 0
      list-style: none
      font-size: var(--fs-sm)

      .n
        min-width: 1.5em
        color: var(--c-muted)
        font-size: var(--fs-xs)
        font-variant-numeric: tabular-nums
        text-align: right

      li
        display: flex
        align-items: center
        gap: var(--sp-1)

      .name
        flex: 1 1 auto
        min-width: 0
        overflow-wrap: anywhere

      .icon-btn:disabled
        opacity: .5
        cursor: default

    .unsent
      display: flex
      align-items: flex-start
      gap: var(--sp-1)
      color: var(--c-danger)
      font-size: var(--fs-sm)

    .send
      display: flex
      justify-content: flex-end

  .cut
    display: flex
    flex-wrap: wrap
    grid-area: 3 / 2 / 4 / -1
    align-items: center
    gap: var(--sp-1)
    padding: var(--sp-2) var(--sp-3)
    border-bottom: 1px solid var(--c-border)

    .at
      min-width: 5.5em
      color: var(--c-muted)
      font-size: var(--fs-sm)
      font-variant-numeric: tabular-nums
      text-align: center

    .ends
      display: flex
      flex-wrap: wrap
      gap: var(--sp-2)
      margin-left: auto

  // Where the take on show stands, when it made nothing to show.
  .aside
    display: flex
    flex-direction: column
    gap: var(--sp-1)
    padding: var(--sp-2) var(--sp-3) 0

  // ... in the room of what the other takes made, when one of them made something
  .room
    justify-content: center
    align-items: center
    width: 100%
    max-height: 70vh
    padding: var(--sp-3)
    background: var(--c-surface)

    &.wide
      aspect-ratio: 16 / 9

    &.tall
      aspect-ratio: 9 / 16

    &.square
      aspect-ratio: 1

  // The last frames of the takes that were made, side by side in the place of the player:
  // as many in a row as fit, three or so in a wide card and two in a narrow one. Each is
  // whole, with its number (and the name of its model) on it; the take on show has the accent
  // around it, as its pill has.
  .frames
    display: grid
    grid-template-columns: repeat(auto-fill, minmax(max(104px, 30%), 1fr))
    gap: var(--sp-2)
    padding: var(--sp-2) var(--sp-3)

  .tile
    position: relative
    min-width: 0
    border: 2px solid transparent
    border-radius: var(--radius-sm)
    cursor: pointer
    // a double click adopts the take, and selects no words
    user-select: none

    input
      position: absolute
      opacity: 0
      pointer-events: none

    &:hover
      background: var(--c-hover-1)

    &:has(input:checked)
      border-color: var(--c-accent)
      background: var(--c-accent-subtle)

    &:has(input:focus-visible)
      outline: 2px solid var(--c-accent)
      outline-offset: 2px

    video
      width: 100%
      max-height: none
      object-fit: contain

  // what a last frame is, over the bottom left corner of its picture as the name of a slot
  // is: on the scrim, in white
  .tag
    position: absolute
    z-index: 1
    bottom: var(--sp-1)
    left: var(--sp-1)
    display: flex
    align-items: center
    gap: var(--sp-1)
    max-width: calc(100% - 8px)
    padding: 0 var(--sp-2)
    border-radius: var(--radius-sm)
    background: var(--c-scrim)
    color: #fff
    font-size: var(--fs-xs)
    font-variant-numeric: tabular-nums
    line-height: 1.6

    .model
      color: inherit

  // the takes, and at the right end of their row what lays their last frames side by side
  .takes-row
    display: flex
    align-items: flex-start
    gap: var(--sp-2)

    .takes
      flex: 1
      min-width: 0

  // in the middle of the first row of pills (32px), on or off
  .frames-on
    flex-shrink: 0
    margin-top: -2px
    color: var(--c-muted)

    &[aria-pressed="true"]
      background: var(--c-accent-subtle)
      color: var(--c-accent)

  // The takes of a job of several, under the operations: a pill for each, which shows the
  // take, with its number, where it stands and whether it is adopted.
  .takes
    display: flex
    flex-wrap: wrap
    align-items: center
    gap: var(--sp-1) var(--sp-2)

    // the takes of each model keep together on a line while they fit, and stand apart from
    // those of the next model
    &.grouped
      column-gap: var(--sp-4)

  .group
    display: flex
    flex-wrap: wrap
    align-items: center
    gap: var(--sp-1) var(--sp-2)
    min-width: 0
    max-width: 100%

  // the name of a model and its first take, which wrap together: a long name is cut short
  // within the card
  .lead
    display: flex
    align-items: center
    gap: var(--sp-2)
    min-width: 0
    max-width: 100%

  .model
    min-width: 0
    max-width: 14em
    overflow: hidden
    color: var(--c-muted)
    font-size: var(--fs-xs)
    text-overflow: ellipsis
    white-space: nowrap

  .pick
    cursor: pointer
    // a double click adopts the take, and selects no words
    user-select: none

    input
      position: absolute
      opacity: 0
      pointer-events: none

    &:hover .pill
      background: var(--c-hover-1)

    input:checked + .pill
      border-color: var(--c-accent)
      background: var(--c-accent-subtle)

    input:focus-visible + .pill
      outline: 2px solid var(--c-accent)
      outline-offset: 2px

    // being stopped, to go once it has
    &.stopping .pill
      opacity: 0.5

  .pill
    display: flex
    align-items: center
    justify-content: center
    gap: var(--sp-1)
    min-width: 36px
    height: 32px
    padding: 0 var(--sp-2)
    border: 1px solid var(--c-border)
    border-radius: var(--radius-full)
    font-size: var(--fs-sm)
    font-variant-numeric: tabular-nums

    .spinner
      width: 12px
      height: 12px
      margin: 0

  // the marks of a take: where it stands
  .sign-of
    display: flex
    font-size: var(--fs-xs)

    &.muted
      color: var(--c-muted)

    &.danger
      color: var(--c-danger)

  // the take that is adopted: its number in bold and in the accent colour, the colour of the
  // border of the take on show, whichever take that is; by weight as well as by colour, and
  // what it is called says so too
  .adopted
    color: var(--c-accent)
    font-weight: 700

  .body
    display: flex
    flex-direction: column
    grid-area: 4 / 2 / 5 / -1
    gap: var(--sp-2)
    padding: var(--sp-2) var(--sp-3) var(--sp-3)

  p
    margin: 0

  .state-line
    display: flex
    align-items: center
    gap: var(--sp-2)
    color: var(--c-muted)
    font-size: var(--fs-sm)
    font-variant-numeric: tabular-nums

    .spinner
      flex-shrink: 0
      margin-right: 0

    &.busy
      color: var(--c-on-surface)

    &.danger
      color: var(--c-danger)

  .words
    overflow-wrap: anywhere
    font-size: var(--fs-md)
    line-height: 1.5

  // the steps of a still, numbered
  .steps
    margin: 0
    padding-left: 1.5em

  // folded: the first step cut short, and how many follow it, which is not cut
  .job:not(.open) .words.stepped
    display: flex
    min-width: 0

    .first
      min-width: 0
      overflow: hidden
      text-overflow: ellipsis

    .more
      flex-shrink: 0
      color: var(--c-muted)

  .midway
    display: flex
    flex-wrap: wrap
    gap: var(--sp-1)
    margin-top: var(--sp-2)

    img
      display: block
      height: 48px
      max-width: 96px
      border: 1px solid var(--c-border)
      border-radius: var(--radius-sm)
      object-fit: contain

  // what was said back, then what the prompt left out and where it differs, a line each
  .gist
    overflow-wrap: anywhere
    color: var(--c-muted)
    font-size: var(--fs-sm)
    white-space: pre-line

  .foot
    display: flex
    flex-wrap: wrap
    align-items: center
    gap: var(--sp-2)

  .meta
    color: var(--c-muted)
    font-size: var(--fs-xs)
    font-variant-numeric: tabular-nums
    white-space: nowrap

  // what the job was made with: a long name of a model wraps
  .made
    min-width: 0
    overflow-wrap: anywhere
    white-space: normal

  .used
    width: 48px
    height: 30px
    border: 1px solid var(--c-border)
    border-radius: var(--radius-sm)
    object-fit: cover

  .actions
    display: flex
    flex-wrap: wrap
    justify-content: flex-end
    gap: var(--sp-1)
    margin-left: auto

    // what cannot be used now keeps its place
    .icon-btn:disabled, .icon-btn[aria-disabled="true"]
      opacity: 0.5
      cursor: default

      &:hover
        background: transparent

  // nothing to stop: the place stays, and nothing is there to press, to reach or to read
  .unseen
    visibility: hidden

  // a narrow card keeps the operations of a video on one line: the icons stand apart within
  // their 36px all the same
  @media (max-width: 359.98px)
    .actions
      gap: 0

  details
    color: var(--c-muted)
    font-size: var(--fs-sm)

    summary
      width: fit-content
      cursor: pointer

  .reason
    margin-top: var(--sp-2)
    overflow-wrap: anywhere
    color: var(--c-danger)

  .said
    margin-top: var(--sp-2)
    overflow-wrap: anywhere
    white-space: pre-line

  pre
    margin: var(--sp-2) 0 0
    padding: var(--sp-2)
    border-radius: var(--radius-sm)
    background: var(--c-surface)
    color: var(--c-on-surface)
    font-family: inherit
    font-size: var(--fs-xs)
    line-height: 1.6
    white-space: pre-wrap
    overflow-wrap: anywhere

  .lines
    margin-top: var(--sp-2)
</style>
