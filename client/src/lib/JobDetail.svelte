<script lang="ts">
  import { tick, type Snippet } from "svelte";

  import {
    jobRefVideoUrl,
    jobSpeechUrl,
    type Handed,
    type Info,
    type Job,
    type RippleAnchorInput,
    type Take,
    type TakeOptions,
  } from "./api";
  import {
    formatCueClock,
    formatCueLocation,
    mapTimeToClip,
    roundTenths,
    type DirectedCue,
  } from "./cue";
  import Deposit from "./Deposit.svelte";
  import Icon from "./Icon.svelte";
  import Menu, { type MenuEntry } from "./Menu.svelte";
  import { menuOpener, middleClick } from "./press";
  import RefineModal from "./RefineModal.svelte";
  import {
    frameForSeconds,
    rippleStillCandidates,
    validateRippleAnchors,
    type RippleStillCandidate,
  } from "./ripple";
  import { shelf } from "./shelf.svelte";
  import { formatSpeechLabel } from "./speech";
  import {
    byModel,
    choices,
    forgets,
    lastFrames,
    made as hasMade,
    neighborTake,
    onOffer,
    playsOnTurn,
    stoppable,
    takeFile,
    takeHint,
    takeLine,
    takeMenu,
    takeModel,
    takeName,
    tookLine,
    twice,
    UNOFFERED,
    viewed,
    type TakeAction,
  } from "./takes";
  import {
    backgroundLabel,
    frameAt,
    frameCount,
    frameName,
    lastFrameTime,
    madeWith,
    pictureName,
    status,
    thumbName,
    unfinished,
    when,
    type Timed,
  } from "./view";
  import {
    canCopyStyleFrom,
    canFinish1mp,
    canRefine,
    canRemoveBackground,
    canSettle,
    canUpscale,
    isArchived,
    isBridgingCut,
    isCutVideo,
    isKeyframe,
    isMilestone,
    isRoughVideo,
    jobRoleLabel,
    rerollQualityLabel,
    takeBadges,
    takeQualityOpts,
  } from "./workbench";

  let {
    job,
    info,
    now,
    usual,
    fps,
    wide = false,
    stageTabs,
    hasPrev = false,
    hasNext = false,
    sourceJob = null,
    derivedJobs = [],
    stillCandidates = [],
    onprev,
    onnext,
    onclose,
    onagain,
    onwith,
    onrefine,
    onfinish1mp,
    onupscale,
    onremoveBackground,
    onmilestone,
    onarchive,
    oncreatekeyframe,
    onopenjob,
    onrefineStill,
    ongachaFromStill,
    onorbitFromStill,
    oncopystyle,
    ondirect,
    onripple,
    onedit,
    oncancel,
    ondelete,
    ondiscard,
    onforget,
    onsettle,
    onchoose,
    onretake,
    onmove,
  }: {
    job: Job;
    info: Info;
    now: number;
    usual: (made: Timed | Job) => number | null;
    fps: number;
    /** Wide theater mode when the left column is collapsed. */
    wide?: boolean;
    /** Optional stage-switch tabs rendered in the top bar for a single unified header row. */
    stageTabs?: Snippet;
    hasPrev?: boolean;
    hasNext?: boolean;
    /** Source video job referenced by `job.source`, if still present. */
    sourceJob?: Job | null;
    /** Keyframe candidates / confirmed KFs extracted from this video job. */
    derivedJobs?: Job[];
    /** Finished stills in the same label offered as 1-click H3 Ripple anchor picks. */
    stillCandidates?: Job[];
    onprev?: () => void;
    onnext?: () => void;
    onclose: () => void;
    /** Queue more takes on this job with the same model and preserved draft quality. */
    onagain: (model: string | null, opts: TakeOptions) => void;
    /** Queue takes with other/all models preserving draft quality. */
    onwith: (models: string[], opts: TakeOptions) => void;
    /** Refine a draft video take with the same seed at full model steps, optionally chaining 2x upscale. */
    onrefine: (n: number, opts?: { upscale?: boolean }) => void;
    /** One-shot rough video finish: standard steps -> SeedVR2 1.0MP in a single take. */
    onfinish1mp?: (n: number) => void;
    /** 2x AI-upscale a finished video or still take. */
    onupscale: (n: number) => void;
    /** Remove background from a finished still take with BEN3. */
    onremoveBackground?: (n: number) => void;
    /** Promote/confirm or unpin this job on the Storyboard (optionally adopting take `chosen`). */
    onmilestone: (next: boolean, chosen?: number) => void;
    /** Manually move this non-milestone job into or out of the label's archive (`保管庫`). */
    onarchive?: (archived: boolean) => void;
    /** Drop a captured frame PNG directly into `作業場` as a `KF候補` (zero re-encoding/degradation). */
    oncreatekeyframe: (
      file: File,
      meta: { take: number; timeSecs: number; kind: "current" | "last" },
    ) => Promise<Job | null> | void;
    /** Open another job in detail (provenance link between source video and derived KF). */
    onopenjob?: (id: string) => void;
    /** Send finished still take `n` to KF候補 mode as base image for another refinement pass. */
    onrefineStill: (n: number) => void;
    /** Send finished still take `n` to ラフ動画 mode as starting frame. */
    ongachaFromStill: (n: number) => void;
    /** Send finished still take `n` to 本動画カット mode as a 360° frozen-instant camera orbit turnaround. */
    onorbitFromStill?: (n: number) => void;
    /** Copy prompt, setting and reference pictures into the workbench without wiping start/end frames. */
    oncopystyle?: () => void;
    /** Translate timestamped Japanese directing cue(s), splice into the prompt timeline, and retake or edit. */
    ondirect?: (
      take: Take,
      cues: DirectedCue[],
      opts: { keepSeed: boolean; mode: "submit" | "edit" },
    ) => Promise<void> | void;
    /** Propagate 1..=2 edited anchor frames onto finished video take `take` using H3 Ripple. */
    onripple?: (
      take: Take,
      anchors: RippleAnchorInput[],
      opts: { note?: string },
    ) => Promise<void> | void;
    onedit: () => void;
    oncancel: () => void;
    ondelete: () => void;
    ondiscard: () => void;
    onforget: (n: number) => void;
    onsettle: (n: number) => void;
    onchoose: (n: number) => void;
    onretake: (n: number) => void;
    onmove: () => void;
  } = $props();

  let viewing = $state<number | null>(null);
  let pendingNext = $state<{ deleted: number; next: number } | null>(null);
  let lastJobId = "";
  let menu = $state<{ n: number; x: number; y: number } | null>(null);
  let models = $state<{ x: number; y: number } | null>(null);
  let jobMenu = $state<{ x: number; y: number } | null>(null);
  let refining = $state<number | null>(null);
  let stillShape = $state<number | null>(null);
  let directOpen = $state(false);
  let directTimeText = $state("0.0");
  let directTimeManual = $state(false);
  let directText = $state("");
  let directQueue = $state<DirectedCue[]>([]);
  let directKeepSeed = $state(true);
  let directBusy = $state(false);
  let directError = $state<string | null>(null);
  let directBox = $state<HTMLDivElement | undefined>();
  let directInput = $state<HTMLInputElement | undefined>();

  interface RippleSlotState {
    timeText: string;
    timeManual: boolean;
    source: File | string | null;
    previewUrl: string | null;
    objectUrl: string | null;
    label: string;
  }

  function makeRippleSlot(secs: number): RippleSlotState {
    return {
      timeText: roundTenths(secs).toFixed(1),
      timeManual: false,
      source: null,
      previewUrl: null,
      objectUrl: null,
      label: "",
    };
  }

  let rippleOpen = $state(false);
  let rippleSlots = $state<RippleSlotState[]>([makeRippleSlot(0)]);
  let rippleActiveIdx = $state(0);
  let ripplePickingIdx = $state(0);
  let rippleNote = $state("");
  let rippleBusy = $state(false);
  let rippleError = $state<string | null>(null);
  let rippleDropIdx = $state<number | null>(null);
  let rippleBox = $state<HTMLDivElement | undefined>();
  let rippleFileInput = $state<HTMLInputElement | undefined>();

  function revokeRippleSlot(slot: RippleSlotState) {
    if (slot.objectUrl) {
      URL.revokeObjectURL(slot.objectUrl);
      slot.objectUrl = null;
    }
  }

  function resetRippleState() {
    for (const slot of rippleSlots) {
      revokeRippleSlot(slot);
    }
    rippleOpen = false;
    rippleSlots = [makeRippleSlot(0)];
    rippleActiveIdx = 0;
    ripplePickingIdx = 0;
    rippleNote = "";
    rippleBusy = false;
    rippleError = null;
    rippleDropIdx = null;
  }

  $effect(() => {
    return () => {
      for (const slot of rippleSlots) {
        if (slot.objectUrl) {
          URL.revokeObjectURL(slot.objectUrl);
        }
      }
    };
  });

  // When switching to another job, reset view state to that job's default take.
  $effect(() => {
    const id = job.id;
    if (id !== lastJobId) {
      lastJobId = id;
      viewing = job.take;
      pendingNext = null;
      menu = null;
      models = null;
      jobMenu = null;
      refining = null;
      stillShape = null;
      directOpen = false;
      directTimeText = "0.0";
      directTimeManual = false;
      directText = "";
      directQueue = [];
      directKeepSeed = true;
      directBusy = false;
      directError = null;
      resetRippleState();
    }
  });

  // Once a deleted active take leaves `job.takes`, move to the adjacent pill in visual order.
  $effect.pre(() => {
    if (
      pendingNext &&
      !job.takes.some((take) => take.n === pendingNext!.deleted)
    ) {
      const target = pendingNext.next;
      pendingNext = null;
      if (job.takes.some((take) => take.n === target)) {
        viewing = target;
      }
    }
  });

  const standing = $derived(status(job, now, usual(job)));
  const several = $derived(job.takes.length > 1);
  const at = $derived(viewed(job, viewing));
  const atMade = $derived(hasMade(at));
  const milestone = $derived(isMilestone(job));
  const archived = $derived(isArchived(job));
  const keyframe = $derived(isKeyframe(job));
  const bridging = $derived(isBridgingCut(job));
  const cutVideo = $derived(isCutVideo(job));
  const finish1mpable = $derived(
    Boolean(onfinish1mp) && canFinish1mp(job, at, info),
  );
  const refinable = $derived(!finish1mpable && canRefine(job, at));
  const upscalable = $derived(!finish1mpable && canUpscale(job, at, info));
  const removableBackground = $derived(
    Boolean(onremoveBackground) && canRemoveBackground(job, at, info),
  );
  const chainable = $derived(refinable && upscalable);
  const settlable = $derived(canSettle(job, at));
  const adoptedAt = $derived(job.chosen === at.n);
  const with_ = $derived(
    madeWith(
      { ...job, model: at.model, image_model: at.image_model },
      !several,
    ),
  );
  const groups = $derived(byModel(job, info));
  function modelName(take: Take): string | null {
    return groups.length > 1
      ? (groups.find((group) => group.takes.includes(take))?.name ?? null)
      : null;
  }
  const offered = (take: Take) => onOffer(job, take, info);
  const atOffered = $derived(offered(at));
  const others = $derived(choices(job.kind, info));
  const finished = $derived(!unfinished([job]));
  const still = $derived(job.kind === "still");
  const directClipCount = $derived(
    job.clip_prompts && job.clip_prompts.length > 0
      ? job.clip_prompts.length
      : job.prompt && job.prompt.trim() !== ""
        ? 1
        : 0,
  );
  const canDirect = $derived(
    !still && Boolean(ondirect) && directClipCount > 0,
  );
  const directMaxSecs = $derived.by(() => {
    const d = video?.duration;
    if (typeof d === "number" && Number.isFinite(d) && d > 0) {
      return roundTenths(d);
    }
    return Math.max(1, job.seconds);
  });
  const directTimeSecs = $derived.by(() => {
    const parsed = Number.parseFloat(directTimeText);
    if (!Number.isFinite(parsed) || parsed < 0) {
      return 0;
    }
    return Math.min(directMaxSecs, roundTenths(parsed));
  });
  const directTarget = $derived(
    mapTimeToClip(
      directTimeSecs,
      Math.max(1, job.seconds),
      Math.max(1, directClipCount),
      job.pictures.last !== null,
    ),
  );
  const canSubmitDirect = $derived(
    directText.trim() !== "" || directQueue.length > 0,
  );
  const canRipple = $derived(
    !still && Boolean(info.ripple) && Boolean(onripple),
  );
  const rippleStills = $derived(
    rippleOpen
      ? rippleStillCandidates(stillCandidates, job.id).slice(0, 6)
      : [],
  );
  function rippleSlotSecs(slot: RippleSlotState): number {
    const parsed = Number.parseFloat(slot.timeText);
    if (!Number.isFinite(parsed) || parsed < 0) {
      return 0;
    }
    return Math.min(directMaxSecs, roundTenths(parsed));
  }
  const rippleValidation = $derived(
    validateRippleAnchors(
      rippleSlots.map((slot) => ({
        timeSecs: rippleSlotSecs(slot),
        ready: slot.source !== null,
      })),
      fps,
    ),
  );
  const rippleReadyCount = $derived(
    rippleSlots.filter((slot) => slot.source !== null).length,
  );
  const rippleSpanError = $derived(
    rippleReadyCount >= 2 ? rippleValidation : null,
  );
  const templated = $derived((job.templates?.length ?? 0) > 0);
  const isImportedKeyframe = $derived(
    still && job.raw && job.prompt === null && job.image_model === null,
  );
  const rerollOpts = $derived(takeQualityOpts(job, at, 1));
  const rerollQualityText = $derived(
    still ? null : rerollQualityLabel(rerollOpts),
  );
  const steps = $derived([
    { instruction: job.instruction, prompt: job.prompt },
    ...(job.steps ?? []),
  ]);
  const stepModels = $derived(
    templated
      ? [
          job.image_model?.name ?? null,
          ...(job.steps ?? []).map((step) => step.model?.name ?? null),
        ]
      : [],
  );
  const midway = $derived(
    (at.midway ?? []).map(
      (_, k) => `/api/jobs/${job.id}/takes/${at.n}/midway/${k + 1}`,
    ),
  );
  const made = $derived(takeFile(job, at.n));
  const saved = $derived(
    several
      ? { href: `${made}?download`, name: `${job.id}-${at.n}.png` }
      : { href: `/api/jobs/${job.id}/still?download`, name: `${job.id}.png` },
  );
  const aside = $derived.by(() => {
    if (atMade) {
      return null;
    }
    const said = status(
      { ...at, kind: job.kind, chain_clips: job.chain_clips },
      now,
      usual(at),
    );
    const reason = at.failure?.message ?? null;
    return said.text || reason
      ? { text: said.text ? said : null, reason }
      : null;
  });
  const anyMade = $derived(job.takes.some(hasMade));
  const doneCount = $derived(job.takes.filter((take) => hasMade(take)).length);
  const canStop = $derived(stoppable(job));
  let stopper = $state<HTMLButtonElement>();
  let detailEl = $state<HTMLElement | undefined>();

  $effect.pre(() => {
    if (!canStop && stopper && document.activeElement === stopper) {
      for (const place of [
        detailEl?.querySelector<HTMLElement>(".takes input:checked"),
        detailEl?.querySelector<HTMLElement>(".close-btn"),
        detailEl?.querySelector<HTMLElement>(".back-btn"),
        moreBtn,
      ]) {
        if (place?.isConnected) {
          place.focus();
          if (document.activeElement === place) {
            break;
          }
        }
      }
    }
  });

  function nameOf(take: Take): string {
    const said = status(
      { ...take, kind: job.kind, chain_clips: job.chain_clips },
      now,
      usual(take),
    ).text;
    return takeName(
      take,
      said || "出来た",
      take.n === job.using,
      modelName(take),
    );
  }

  function fromStart() {
    if (video) {
      video.currentTime = 0;
      video.play().catch(() => undefined);
    }
  }

  async function turn(n: number) {
    pendingNext = null;
    viewing = n;
    const take = job.takes.find((one) => one.n === n);
    if (take && playsOnTurn(job, take)) {
      await tick();
      fromStart();
    }
  }

  function again(take: Take) {
    if (take.n === at.n && playsOnTurn(job, take) && video?.paused) {
      fromStart();
    }
  }

  function pressedTwice(take: Take) {
    const does = twice(job, take, offered(take));
    if (does === "adopt") {
      onchoose(take.n);
    } else if (does === "retake") {
      onretake(take.n);
    }
  }

  const menuTake = $derived(
    job.takes.find((take) => take.n === menu?.n) ?? null,
  );
  let back: HTMLElement | null = null;

  function openMenu(n: number, pick: HTMLElement) {
    const rect = (pick.querySelector(".pill") ?? pick).getBoundingClientRect();
    back = pick.querySelector("input");
    models = null;
    jobMenu = null;
    menu = { n, x: rect.left, y: rect.bottom };
  }

  function closeMenu() {
    menu = null;
    back?.focus();
  }

  $effect(() => {
    if (menu && !menuTake) {
      closeMenu();
    }
  });

  let another = $state<HTMLButtonElement | undefined>();

  function toggleModels() {
    if (models) {
      models = null;
      return;
    }
    const rect = another?.getBoundingClientRect();
    menu = null;
    jobMenu = null;
    models = { x: rect?.left ?? 0, y: rect?.bottom ?? 0 };
  }

  function closeModels() {
    models = null;
    another?.focus();
  }

  const modelItems = $derived<MenuEntry[]>([
    ...others.map((name) => ({
      text: name,
      onselect: () => onwith([name], takeQualityOpts(job, at, 1)),
    })),
    { separator: true },
    {
      text: "全部のモデルで作る",
      onselect: () => onwith(others, takeQualityOpts(job, at, 1)),
    },
  ]);

  let moreBtn = $state<HTMLButtonElement | undefined>();

  function toggleJobMenu() {
    if (jobMenu) {
      jobMenu = null;
      return;
    }
    const rect = moreBtn?.getBoundingClientRect();
    menu = null;
    models = null;
    jobMenu = { x: rect?.left ?? 0, y: rect?.bottom ?? 0 };
  }

  function closeJobMenu() {
    jobMenu = null;
    moreBtn?.focus();
  }

  const jobMenuItems = $derived.by((): MenuEntry[] => {
    const copyable = canCopyStyleFrom(job);
    const items: MenuEntry[] = [];
    if (oncopystyle) {
      items.push({
        text: "プロンプトと設定画をコピー",
        disabled: !copyable,
        note: copyable ? undefined : "直接追加した画像です",
        onselect: oncopystyle,
      });
    }
    items.push({
      text: "条件を丸ごと読み込む",
      disabled: templated || isImportedKeyframe,
      note: isImportedKeyframe
        ? "直接追加した画像です"
        : templated
          ? "調整テンプレートの仕事です"
          : undefined,
      onselect: onedit,
    });
    // Rough videos (ラフ動画) keep "promote as standalone cut" tucked in ⋯ so the main bar stays focused on KF候補.
    if (!still && !bridging && (!job.cut || milestone) && anyMade) {
      items.push({
        text: milestone
          ? "本編カット指定を外す"
          : "本編カットとして絵コンテに載せる",
        onselect: toggleMilestone,
      });
    }
    if (settlable) {
      items.push({
        text: "本採用（他を消す）",
        danger: true,
        onselect: () => onsettle(at.n),
      });
    }
    if (onarchive && !milestone) {
      items.push({
        text: archived ? "作業場へ戻す" : "保管庫へ送る",
        onselect: () => onarchive(!archived),
      });
    }
    items.push(
      {
        text: "ラベルを移す",
        onselect: onmove,
      },
      { separator: true },
      {
        text: "この仕事を丸ごと消す",
        danger: true,
        onselect: ondelete,
      },
    );
    return items;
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

  function forget(n: number) {
    if (job.takes.length === 1) {
      ondiscard();
    } else {
      onforget(n);
    }
  }

  /** Deletes the currently selected video or still take via keyboard shortcut (`Del`). */
  export function deleteViewed(): boolean {
    if (!forgets(at)) {
      return false;
    }
    if (job.takes.length === 1 && milestone) {
      ondelete();
      return true;
    }
    if (job.takes.length > 1) {
      const next = neighborTake(
        groups.flatMap((group) => group.takes),
        at.n,
      );
      pendingNext = next === null ? null : { deleted: at.n, next };
    }
    forget(at.n);
    return true;
  }

  function menuItems(take: Take): MenuEntry[] {
    return takeMenu(job, take, offered(take)).map((entry) =>
      "separator" in entry
        ? entry
        : {
            text: entry.text,
            note: entry.note,
            disabled: entry.disabled,
            danger: entry.action === "delete",
            onselect: () => act(entry.action, take),
          },
    );
  }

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

  const frames = $derived(lastFrames(job, info));
  const comparable = $derived(frames.length > 1);
  const grid = $derived(comparable && shelf.lastFrames);
  const tiles = $state<Record<number, HTMLVideoElement | null>>({});

  function toEnd(element: HTMLVideoElement) {
    const end = lastFrameTime(element.duration, fps);
    if (end !== null && element.currentTime !== end) {
      element.pause();
      element.currentTime = end;
    }
  }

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

  let creatingKf = $state(false);

  /** Draws the frame shown of the take shown, or with `last` its last frame, and tells where it is. */
  async function captureFrame(
    kind: "current" | "last",
  ): Promise<{ file: File; take: number; timeSecs: number } | null> {
    const source = grid ? tiles[at.n] : video;
    if (!source) {
      return null;
    }
    source.pause();
    await measured(source);
    const prevTime = source.currentTime;
    if (kind === "last") {
      toEnd(source);
    }
    await settled(source);
    const timeSecs = Math.round(source.currentTime * 100) / 100;
    const of = frameCount(source.duration, fps);
    const n = frameAt(source.currentTime, fps, of);
    const file = await drawn(source, frameName(job.id, n));
    if (
      kind === "last" &&
      !grid &&
      Math.abs(source.currentTime - prevTime) > 0.01
    ) {
      source.currentTime = prevTime;
    }
    return file ? { file, take: at.n, timeSecs } : null;
  }

  /** Captures either the current scrubbed frame or the last frame and drops it straight into 作業場 as a KF候補. */
  async function captureForKeyframe(kind: "current" | "last") {
    if (creatingKf) {
      return;
    }
    creatingKf = true;
    try {
      const frame = await captureFrame(kind);
      if (frame) {
        await oncreatekeyframe(frame.file, {
          take: frame.take,
          timeSecs: frame.timeSecs,
          kind,
        });
      }
    } finally {
      creatingKf = false;
    }
  }

  /** The picture being handed in to image-desk's inbox, shown from `preview`, and what it is. */
  let depositing = $state<{
    handed: Handed;
    preview: string;
    what: string;
  } | null>(null);

  /** Draws the frame shown and opens the window that hands it in to image-desk's inbox. */
  async function depositFrame() {
    if (creatingKf) {
      return;
    }
    creatingKf = true;
    try {
      const frame = await captureFrame("current");
      if (frame) {
        depositing = {
          handed: {
            file: frame.file,
            frame: {
              job_id: job.id,
              take: frame.take,
              time_secs: frame.timeSecs,
            },
          },
          preview: URL.createObjectURL(frame.file),
          what: `テイク ${frame.take}・${frame.timeSecs.toFixed(2)} 秒のコマ`,
        };
      }
    } finally {
      creatingKf = false;
    }
  }

  function closeDeposit() {
    if (depositing?.preview.startsWith("blob:")) {
      URL.revokeObjectURL(depositing.preview);
    }
    depositing = null;
  }

  function toggleFrames() {
    shelf.lastFrames = !shelf.lastFrames;
  }

  function toggleMilestone() {
    const next = !milestone;
    // Pinning an unadopted finished take to Storyboard also adopts it in one tap.
    const adopt = next && atMade && job.chosen === null ? at.n : undefined;
    onmilestone(next, adopt);
  }

  function syncDirectTime(force = false) {
    if (!directOpen || !video || (directTimeManual && !force)) {
      return;
    }
    if (force) {
      directTimeManual = false;
    }
    directTimeText = roundTenths(video.currentTime).toFixed(1);
  }

  async function toggleDirect() {
    if (directOpen) {
      directOpen = false;
      directError = null;
      return;
    }
    video?.pause();
    rippleOpen = false;
    rippleError = null;
    directTimeManual = false;
    directTimeText = roundTenths(video?.currentTime ?? 0).toFixed(1);
    directError = null;
    directOpen = true;
    await tick();
    directBox?.scrollIntoView?.({ block: "center" });
    directInput?.focus({ preventScroll: true });
  }

  function syncRippleTime(force = false) {
    if (!rippleOpen || !video) {
      return;
    }
    const slot = rippleSlots[rippleActiveIdx];
    if (!slot || (slot.timeManual && !force)) {
      return;
    }
    if (force) {
      slot.timeManual = false;
    }
    slot.timeText = roundTenths(video.currentTime).toFixed(1);
  }

  async function toggleRipple() {
    if (rippleOpen) {
      rippleOpen = false;
      rippleError = null;
      return;
    }
    video?.pause();
    directOpen = false;
    directError = null;
    rippleError = null;
    const nowSecs = roundTenths(video?.currentTime ?? 0);
    if (rippleSlots.length === 0) {
      rippleSlots = [makeRippleSlot(nowSecs)];
    } else if (rippleSlots[0].source === null && !rippleSlots[0].timeManual) {
      rippleSlots[0].timeText = nowSecs.toFixed(1);
    }
    rippleActiveIdx = 0;
    rippleOpen = true;
    await tick();
    rippleBox?.scrollIntoView?.({ block: "nearest" });
  }

  function closeRipple() {
    if (rippleBusy) {
      return;
    }
    rippleOpen = false;
    rippleError = null;
  }

  function pickRippleStill(idx: number, cand: RippleStillCandidate) {
    const slot = rippleSlots[idx];
    if (!slot) {
      return;
    }
    revokeRippleSlot(slot);
    slot.source = `still:${cand.job.id}`;
    slot.previewUrl = cand.thumbUrl;
    slot.label = cand.label;
    if (cand.suggestedTimeSecs !== null && !slot.timeManual) {
      slot.timeText = cand.suggestedTimeSecs.toFixed(1);
    }
    rippleActiveIdx = idx;
    rippleError = null;
  }

  function pickRippleFile(idx: number, file: File) {
    const slot = rippleSlots[idx];
    if (!slot) {
      return;
    }
    revokeRippleSlot(slot);
    const url = URL.createObjectURL(file);
    slot.source = file;
    slot.previewUrl = url;
    slot.objectUrl = url;
    slot.label = file.name || "選択した画像";
    rippleActiveIdx = idx;
    rippleError = null;
  }

  function openRippleFilePicker(idx: number) {
    ripplePickingIdx = idx;
    rippleActiveIdx = idx;
    if (rippleFileInput) {
      rippleFileInput.value = "";
      rippleFileInput.click();
    }
  }

  function onRippleFileChange(event: Event) {
    const input = event.currentTarget as HTMLInputElement;
    const file = input.files?.[0];
    if (file) {
      pickRippleFile(ripplePickingIdx, file);
    }
    input.value = "";
  }

  function onRippleSlotDrop(idx: number, event: DragEvent) {
    event.preventDefault();
    rippleDropIdx = null;
    if (rippleBusy) {
      return;
    }
    const files = event.dataTransfer?.files;
    if (!files || files.length === 0) {
      return;
    }
    const picked =
      Array.from(files).find((f) => f.type.startsWith("image/")) ?? files[0];
    if (picked) {
      pickRippleFile(idx, picked);
    }
  }

  function clearRippleSlot(idx: number) {
    const slot = rippleSlots[idx];
    if (!slot) {
      return;
    }
    revokeRippleSlot(slot);
    slot.source = null;
    slot.previewUrl = null;
    slot.label = "";
    rippleError = null;
  }

  function addRippleAnchor() {
    if (rippleSlots.length >= 2) {
      return;
    }
    const nextSecs = roundTenths(video?.currentTime ?? directMaxSecs);
    rippleSlots = [...rippleSlots, makeRippleSlot(nextSecs)];
    rippleActiveIdx = 1;
    rippleError = null;
  }

  function removeRippleAnchor(idx: number) {
    if (rippleSlots.length <= 1 || idx < 0 || idx >= rippleSlots.length) {
      return;
    }
    revokeRippleSlot(rippleSlots[idx]);
    rippleSlots = rippleSlots.filter((_, k) => k !== idx);
    rippleActiveIdx = Math.min(rippleActiveIdx, rippleSlots.length - 1);
    rippleError = null;
  }

  async function submitRipple() {
    if (!onripple || rippleBusy || rippleValidation !== null) {
      return;
    }
    const anchors: RippleAnchorInput[] = rippleSlots
      .filter((slot) => slot.source !== null)
      .map((slot) => ({
        timeSecs: rippleSlotSecs(slot),
        source: slot.source!,
      }));
    if (anchors.length === 0) {
      return;
    }
    rippleBusy = true;
    rippleError = null;
    try {
      const note = rippleNote.trim();
      await onripple(at, anchors, note ? { note } : {});
      resetRippleState();
    } catch (error) {
      rippleError =
        error instanceof Error && error.message
          ? error.message
          : "コマ編集を開始できませんでした。もう一度試してください";
    } finally {
      rippleBusy = false;
    }
  }

  function onRippleKeydown(event: KeyboardEvent) {
    if (event.key === "Escape") {
      event.preventDefault();
      event.stopPropagation();
      closeRipple();
    }
  }

  function closeDirect() {
    if (directBusy) {
      return;
    }
    directOpen = false;
    directError = null;
  }

  function queueCurrentCue() {
    const trimmed = directText.trim();
    if (!trimmed) {
      return;
    }
    directQueue = [...directQueue, { timeSecs: directTimeSecs, text: trimmed }];
    directText = "";
    directError = null;
    directInput?.focus();
  }

  function removeQueuedCue(index: number) {
    directQueue = directQueue.filter((_, k) => k !== index);
  }

  async function submitDirect(mode: "submit" | "edit") {
    if (!ondirect || directBusy) {
      return;
    }
    const pendingCue = directText.trim();
    const cues: DirectedCue[] = pendingCue
      ? [...directQueue, { timeSecs: directTimeSecs, text: pendingCue }]
      : [...directQueue];
    if (cues.length === 0) {
      return;
    }
    directBusy = true;
    directError = null;
    try {
      await ondirect(at, cues, { keepSeed: directKeepSeed, mode });
      directOpen = false;
      directText = "";
      directQueue = [];
    } catch (error) {
      directError =
        error instanceof Error && error.message
          ? error.message
          : "演技指導を反映できませんでした。もう一度試してください";
    } finally {
      directBusy = false;
    }
  }

  function onDirectKeydown(event: KeyboardEvent) {
    if (event.key === "Escape") {
      event.preventDefault();
      event.stopPropagation();
      closeDirect();
      return;
    }
    if (event.key === "Enter" && !event.isComposing && canSubmitDirect) {
      event.preventDefault();
      void submitDirect("submit");
    }
  }
</script>

<section
  class="detail"
  class:wide
  aria-label="仕事の詳細"
  data-job={job.id}
  data-phase={job.phase}
  bind:this={detailEl}
>
  <div class="detail-head">
    {#if stageTabs}
      <div class="detail-stage-tabs">
        {@render stageTabs()}
      </div>
    {/if}
    <span class="role-chip" class:primary={keyframe || cutVideo}
      >{jobRoleLabel(job)}</span
    >
    {#if archived}
      <span class="role-chip archive-chip">保管庫</span>
    {/if}
    <span class="meta">
      {when(job.created_unix, new Date(now * 1000))}・{still
        ? "静止画"
        : job.auto_seconds
          ? job.prompt || job.phase === "done"
            ? `${job.seconds} 秒（おまかせ）`
            : "おまかせ（選定中）"
          : `${job.seconds} 秒`}
    </span>
    <span class="nav-btns">
      {#if canStop}
        <button
          class="btn quiet stop-btn"
          bind:this={stopper}
          type="button"
          onclick={oncancel}
        >
          <Icon name="square" />
          <span>止める</span>
        </button>
      {/if}
      <button
        class="icon-btn head-btn"
        type="button"
        aria-label="前の仕事"
        title="前の仕事"
        disabled={!hasPrev}
        onclick={onprev}
      >
        <Icon name="chevron-left" />
      </button>
      <button
        class="icon-btn head-btn"
        type="button"
        aria-label="次の仕事"
        title="次の仕事"
        disabled={!hasNext}
        onclick={onnext}
      >
        <Icon name="chevron-right" />
      </button>
      <button
        class="icon-btn head-btn"
        type="button"
        aria-label="この仕事のメニュー"
        title="この仕事のメニュー"
        aria-haspopup="menu"
        aria-expanded={jobMenu !== null}
        bind:this={moreBtn}
        onclick={toggleJobMenu}
      >
        <Icon name="more-horizontal" />
      </button>
      <button
        class="icon-btn head-btn close-btn"
        type="button"
        aria-label="作成窓口へ戻る"
        title="作成窓口へ戻る"
        onclick={onclose}
      >
        <Icon name="x" />
      </button>
    </span>
  </div>

  <div class="detail-main">
    <div class="media-col">
      <div class="media-pane">
        {#if !grid && atMade}
          {@const activeModel = takeModel(job, at)?.name ?? null}
          {@const activeBadges = takeBadges(at)}
          <div class="media-overlay">
            <span class="media-chip">
              <span class="media-dot" aria-hidden="true"></span>
              <span>テイク {at.n}</span>
              {#if activeModel}
                <span class="media-sep">·</span>
                <span class="media-model">{activeModel}</span>
              {/if}
              {#each activeBadges as badge (badge)}
                <span class="media-sep">·</span>
                <span>{badge}</span>
              {/each}
            </span>
          </div>
        {/if}
        {#if !still && (!isImportedKeyframe || several)}
          <button
            class="overlay-btn frames-on"
            class:in-grid={grid}
            type="button"
            aria-label="最後のコマを並べる"
            title={comparable
              ? "最後のコマを並べる"
              : "最後のコマを並べる（出来たテイクが 2 件で使えます）"}
            aria-pressed={comparable && shelf.lastFrames}
            disabled={!comparable}
            onclick={toggleFrames}
          >
            <Icon name="layout-grid" />
            <span>最後のコマ一覧</span>
          </button>
        {/if}
        {#if grid}
          <div class="frames-wrap">
            <div class="frames-bar">
              <span class="frames-title"
                >最後のコマ一覧（{frames.length} 件）</span
              >
              <button
                class="btn quiet frames-close"
                type="button"
                onclick={toggleFrames}
              >
                <Icon name="x" />
                <span>動画に戻る</span>
              </button>
            </div>
            <div
              class={["frames", job.shape]}
              role="group"
              aria-label="最後のコマ"
            >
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
                    <span class="n" class:adopted={take.n === job.using}
                      >{take.n}</span
                    >
                    {#if model}
                      <span class="model">{model}</span>
                    {/if}
                  </span>
                </label>
              {/each}
            </div>
          </div>
        {:else if atMade && still}
          <a
            class="still"
            class:cutout={at.cutout_from !== undefined}
            href={made}
            target="_blank"
            rel="noreferrer"
          >
            <img
              src={made}
              alt="出来た静止画（別の窓で開く）"
              onload={(event) => {
                const { naturalWidth, naturalHeight } =
                  event.currentTarget as HTMLImageElement;
                stillShape =
                  naturalHeight > 0 ? naturalWidth / naturalHeight : null;
              }}
            />
          </a>
        {:else if atMade}
          <!-- svelte-ignore a11y_media_has_caption -->
          <video
            class={job.shape}
            src={made}
            controls
            playsinline
            preload="metadata"
            bind:this={video}
            ontimeupdate={() => {
              syncDirectTime(false);
              syncRippleTime(false);
            }}
            onseeked={() => {
              syncDirectTime(true);
              syncRippleTime(true);
            }}
          ></video>
        {:else if aside || (anyMade && several)}
          <div
            class={[
              "aside",
              anyMade && several && (still ? "room" : ["room", job.shape]),
            ]}
            style:aspect-ratio={anyMade &&
            several &&
            still &&
            stillShape !== null
              ? `${stillShape}`
              : undefined}
          >
            {#if aside?.text && aside.text.text !== standing.text}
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
      </div>

      {#if anyMade}
        <div class="frame-strip" role="group" aria-label="コマと書き出し操作">
          {#if !still}
            <button
              class="btn strip-btn"
              type="button"
              disabled={!atMade || grid || creatingKf}
              title={!atMade
                ? "出来たテイクで使えます"
                : grid
                  ? "動画表示に戻すと今のコマを切り出せます"
                  : "再生位置のコマをそのまま作業場へ KF候補として追加する"}
              onclick={() => void captureForKeyframe("current")}
            >
              <Icon name="scissors" />
              <span>今のコマで KF候補作成</span>
            </button>
            {#if cutVideo}
              <button
                class="btn strip-btn"
                type="button"
                disabled={!atMade || creatingKf}
                title={atMade
                  ? "最終コマをそのまま作業場へ KF候補として追加する"
                  : "出来たテイクで使えます"}
                onclick={() => void captureForKeyframe("last")}
              >
                <Icon name="image-plus" />
                <span>最終コマで KF候補作成</span>
              </button>
            {/if}
            {#if info.image_desk}
              <button
                class="btn quiet strip-btn strip-right"
                type="button"
                aria-label="今のコマを image-desk へ預ける"
                disabled={!atMade || grid || creatingKf}
                title={!atMade
                  ? "出来たテイクで使えます"
                  : grid
                    ? "動画表示に戻すと今のコマを預けられます"
                    : "再生位置のコマを、してほしい事を添えて image-desk の受信箱へ預ける"}
                onclick={() => void depositFrame()}
              >
                <Icon name="corner-up-right" />
                <span>image-desk へ預ける</span>
              </button>
            {/if}
          {:else}
            {#if info.image_desk}
              <button
                class="btn quiet strip-btn"
                type="button"
                disabled={!atMade}
                title={atMade
                  ? "この静止画を、してほしい事を添えて image-desk の受信箱へ預ける"
                  : "出来たテイクで使えます"}
                onclick={() =>
                  (depositing = {
                    handed: { still: job.id, take: at.n },
                    preview: made,
                    what: `テイク ${at.n} の静止画`,
                  })}
              >
                <Icon name="corner-up-right" />
                <span>image-desk へ預ける</span>
              </button>
            {/if}
            {#if atMade}
              <a
                class="btn strip-btn strip-right"
                href={saved.href}
                download={saved.name}
                title="この静止画を PNG で保存する"
              >
                <Icon name="download" />
                <span>保存</span>
              </a>
            {/if}
          {/if}
        </div>
      {/if}
    </div>

    <div class="body">
      <!-- 1. Decision & finishing card (single Primary CTA + secondary editing actions) -->
      {#if anyMade}
        <div
          class="detail-card decision-card"
          role="group"
          aria-label="このテイクへの操作"
        >
          <div class="card-head">
            <h3 class="card-title">
              {!still && !cutVideo ? "次のステップ" : "判定と仕上げ"}
            </h3>
            {#if (!still || several) && atMade}
              {#if adoptedAt}
                <span class="adopted-chip" role="status">
                  <Icon name="check" />
                  <span>採用中（テイク {at.n}）</span>
                </span>
              {:else}
                <button
                  class="btn compact adopt-btn"
                  type="button"
                  onclick={() => onchoose(at.n)}
                >
                  <Icon name="check" />
                  <span>採用</span>
                </button>
              {/if}
            {/if}
          </div>

          {#if !still}
            <div class="decision-primary">
              {#if cutVideo}
                <button
                  class="btn primary cta-main"
                  class:confirmed={milestone}
                  type="button"
                  aria-pressed={milestone}
                  title="この本動画カットを仕上げ完了にし、通し再生・書き出しの本命にする"
                  onclick={toggleMilestone}
                >
                  <Icon name={milestone ? "star-filled" : "star"} />
                  <span>{milestone ? "カット OK 済み" : "カット OK"}</span>
                </button>
                {#if chainable}
                  <button
                    class="btn cta-side"
                    type="button"
                    title="標準ステップ清書・解像度 2 倍化を選んでキューに入れる"
                    onclick={() => (refining = at.n)}
                  >
                    <Icon name="sparkles" />
                    <span>清書</span>
                  </button>
                {:else if refinable}
                  <button
                    class="btn cta-side"
                    type="button"
                    title="同じ seed・モデル・解像度のまま標準ステップ数で清書する"
                    onclick={() => onrefine(at.n)}
                  >
                    <Icon name="sparkles" />
                    <span>清書</span>
                  </button>
                {:else if upscalable}
                  <button
                    class="btn cta-side"
                    type="button"
                    title={`${shelf.cutUpscale ?? "SeedVR2"} で解像度を 2 倍に高解像度化する`}
                    onclick={() => onupscale(at.n)}
                  >
                    <Icon name="maximize-2" />
                    <span>2 倍化</span>
                  </button>
                {/if}
              {:else}
                <button
                  class="btn primary cta-main"
                  type="button"
                  disabled={!atMade || creatingKf}
                  title={atMade
                    ? "最終コマをそのまま作業場へ KF候補として追加する"
                    : "出来たテイクで使えます"}
                  onclick={() => void captureForKeyframe("last")}
                >
                  <Icon name="image-plus" />
                  <span>最終コマで KF候補作成</span>
                </button>
              {/if}
            </div>

            <div class="decision-secondary">
              {#if !cutVideo}
                {#if finish1mpable && onfinish1mp}
                  <button
                    class="act-btn"
                    type="button"
                    title={at.sample_steps === undefined
                      ? `${shelf.roughUpscale ?? "SeedVR2"} で 1MP 動画へ高解像度化する`
                      : `同じ seed で標準ステップ清書し、続けて ${shelf.roughUpscale ?? "SeedVR2"} で 1MP 化する`}
                    onclick={() => onfinish1mp(at.n)}
                  >
                    <Icon name="sparkles" />
                    <span
                      >{at.sample_steps === undefined
                        ? "1MP 化"
                        : "清書して 1MP 化"}</span
                    >
                  </button>
                {:else if chainable}
                  <button
                    class="act-btn"
                    type="button"
                    title="標準ステップ清書・解像度 2 倍化を選んでキューに入れる"
                    onclick={() => (refining = at.n)}
                  >
                    <Icon name="sparkles" />
                    <span>清書</span>
                  </button>
                {:else}
                  {#if refinable}
                    <button
                      class="act-btn"
                      type="button"
                      title="同じ seed・モデル・解像度のまま標準ステップ数で清書する"
                      onclick={() => onrefine(at.n)}
                    >
                      <Icon name="sparkles" />
                      <span>清書</span>
                    </button>
                  {/if}
                  {#if upscalable}
                    <button
                      class="act-btn"
                      type="button"
                      title={`${shelf.roughUpscale ?? "SeedVR2"} で解像度を 2 倍に高解像度化する`}
                      onclick={() => onupscale(at.n)}
                    >
                      <Icon name="maximize-2" />
                      <span>2 倍化</span>
                    </button>
                  {/if}
                {/if}
              {/if}
              <button
                class="act-btn"
                type="button"
                title="プロンプトや条件を作成窓口へ読み込み直してリテイクする"
                onclick={onedit}
              >
                <Icon name="pencil" />
                <span>リテイク</span>
              </button>
              {#if canDirect}
                <button
                  class="act-btn"
                  class:active={directOpen}
                  type="button"
                  aria-expanded={directOpen}
                  disabled={!atMade || grid}
                  title={!atMade
                    ? "出来たテイクで使えます"
                    : grid
                      ? "動画表示に戻すと演技指導できます"
                      : "停止コマの時刻に日本語の演技指導を差し込んでリテイクする"}
                  onclick={() => void toggleDirect()}
                >
                  <Icon name="megaphone" />
                  <span>演技指導</span>
                </button>
              {/if}
              {#if canRipple}
                <button
                  class="act-btn"
                  class:active={rippleOpen}
                  type="button"
                  aria-expanded={rippleOpen}
                  disabled={!atMade || grid}
                  title={!atMade
                    ? "出来たテイクで使えます"
                    : grid
                      ? "動画表示に戻すとコマ編集できます"
                      : "編集済み静止画をアンカーにして動画全体へ伝播リテイクする"}
                  onclick={() => void toggleRipple()}
                >
                  <Icon name="wand" />
                  <span>コマ編集</span>
                </button>
              {/if}
            </div>
          {:else}
            <div class="decision-primary">
              <button
                class="btn primary cta-main"
                class:confirmed={milestone}
                type="button"
                aria-pressed={milestone}
                title="この静止画を絵コンテの KF（キーフレーム）に採用する"
                onclick={toggleMilestone}
              >
                <Icon name={milestone ? "star-filled" : "star"} />
                <span>{milestone ? "KF 採用済み" : "KF に採用"}</span>
              </button>
            </div>
            <div class="decision-secondary">
              {#if upscalable}
                <button
                  class="act-btn"
                  type="button"
                  title="Kandinsky ImageSR 2.0 で静止画の解像度を 2 倍に高解像度化する"
                  onclick={() => onupscale(at.n)}
                >
                  <Icon name="maximize-2" />
                  <span>2 倍化</span>
                </button>
              {/if}
              {#if removableBackground && onremoveBackground}
                <button
                  class="act-btn"
                  type="button"
                  title="BEN3 で静止画の背景を切り抜いて透過 PNG にする"
                  onclick={() => onremoveBackground(at.n)}
                >
                  <Icon name="scissors" />
                  <span>背景除去</span>
                </button>
              {/if}
              <button
                class="act-btn"
                type="button"
                disabled={!atMade}
                title={atMade
                  ? "この静止画を元画像にして、もう 1 段階補正する"
                  : "出来たテイクで使えます"}
                onclick={() => onrefineStill(at.n)}
              >
                <Icon name="image-plus" />
                <span>もう 1 段補正</span>
              </button>
              <button
                class="act-btn"
                type="button"
                disabled={!atMade}
                title={atMade
                  ? "この静止画を開始画にしてラフ動画を撮る"
                  : "出来たテイクで使えます"}
                onclick={() => ongachaFromStill(at.n)}
              >
                <Icon name="sparkles" />
                <span>ここからラフ動画</span>
              </button>
              {#if onorbitFromStill && info.video_loras?.some((lora) => lora.orbit)}
                <button
                  class="act-btn"
                  type="button"
                  disabled={!atMade}
                  title={atMade
                    ? "この静止画の周囲をカメラが 360° 回転するターンテーブル動画の条件をセットする"
                    : "出来たテイクで使えます"}
                  onclick={() => onorbitFromStill(at.n)}
                >
                  <Icon name="refresh-cw" />
                  <span>360° 回転</span>
                </button>
              {/if}
            </div>
          {/if}
        </div>
      {/if}

      {#if directOpen && canDirect && atMade && !grid}
        <div
          class="direct-box"
          role="region"
          aria-label="演技指導"
          bind:this={directBox}
        >
          <div class="direct-head">
            <label class="direct-time">
              <input
                type="number"
                class="direct-secs"
                min="0"
                max={directMaxSecs}
                step="0.1"
                aria-label="指導する時刻（秒）"
                disabled={directBusy}
                value={directTimeText}
                oninput={(event) => {
                  directTimeManual = true;
                  directTimeText = event.currentTarget.value;
                }}
              />
              <span class="direct-loc">
                {#if directTarget.clipCount > 1}
                  秒・クリップ {directTarget.clipIndex + 1}（{formatCueClock(
                    directTarget.localSecs,
                  )}）
                {:else}
                  秒
                {/if}
              </span>
            </label>
            <button
              class="icon-btn direct-close"
              type="button"
              aria-label="演技指導を閉じる"
              title="閉じる"
              disabled={directBusy}
              onclick={closeDirect}
            >
              <Icon name="x" />
            </button>
          </div>
          {#if directQueue.length > 0}
            <ul class="direct-queue" aria-label="追加済みの演技指導">
              {#each directQueue as item, k (k)}
                {@const itemTarget = mapTimeToClip(
                  item.timeSecs,
                  Math.max(1, job.seconds),
                  Math.max(1, directClipCount),
                  job.pictures.last !== null,
                )}
                <li class="direct-chip">
                  <span class="direct-chip-at"
                    >{formatCueLocation(itemTarget, item.timeSecs)}</span
                  >
                  <span class="direct-chip-text">{item.text}</span>
                  <button
                    class="direct-chip-del"
                    type="button"
                    aria-label={`${item.text} を外す`}
                    disabled={directBusy}
                    onclick={() => removeQueuedCue(k)}
                  >
                    <Icon name="x" />
                  </button>
                </li>
              {/each}
            </ul>
          {/if}
          <div class="direct-row">
            <input
              type="text"
              class="direct-input"
              bind:this={directInput}
              bind:value={directText}
              disabled={directBusy}
              placeholder="例: ここでカメラを見てニコッと微笑む"
              aria-label="演技指導の内容"
              onkeydown={onDirectKeydown}
            />
            <button
              class="btn direct-add"
              type="button"
              disabled={directBusy || directText.trim() === ""}
              title="この時刻の指導を控えて、別の時刻にもう 1 件足す"
              onclick={queueCurrentCue}
            >
              ＋ 別時刻
            </button>
          </div>
          <div class="direct-foot">
            <label
              class="direct-seed"
              title={`今のテイクと同じ seed（${at.seed}）を引き継ぐ`}
            >
              <input
                type="checkbox"
                bind:checked={directKeepSeed}
                disabled={directBusy}
              />
              <span>同じ seed</span>
            </label>
            <div class="direct-actions">
              <button
                class="btn direct-edit"
                type="button"
                disabled={directBusy || !canSubmitDirect}
                onclick={() => void submitDirect("edit")}
              >
                窓口で編集
              </button>
              <button
                class="btn direct-go"
                type="button"
                disabled={directBusy || !canSubmitDirect}
                onclick={() => void submitDirect("submit")}
              >
                {#if directBusy}
                  <span class="spinner" aria-hidden="true"></span>
                  <span>翻訳中…</span>
                {:else}
                  <span>翻訳してリテイク</span>
                {/if}
              </button>
            </div>
          </div>
          {#if directError}
            <p class="direct-err" role="alert">{directError}</p>
          {/if}
        </div>
      {/if}

      {#if rippleOpen && canRipple && atMade && !grid}
        <!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
        <div
          class="ripple-box"
          role="region"
          aria-label="コマ編集"
          bind:this={rippleBox}
          onkeydown={onRippleKeydown}
        >
          <input
            type="file"
            accept="image/png,image/jpeg,image/webp"
            hidden
            bind:this={rippleFileInput}
            onchange={onRippleFileChange}
          />
          <div class="direct-head">
            <div class="ripple-title-row">
              <span class="ripple-title">コマ編集</span>
              <span class="ripple-hint">編集した静止画を前後のコマへ伝播</span>
            </div>
            <button
              class="icon-btn direct-close"
              type="button"
              aria-label="コマ編集を閉じる"
              title="閉じる"
              disabled={rippleBusy}
              onclick={closeRipple}
            >
              <Icon name="x" />
            </button>
          </div>
          <div class="ripple-slots">
            {#each rippleSlots as slot, idx (idx)}
              {@const secs = rippleSlotSecs(slot)}
              {@const frame = frameForSeconds(secs, fps, directMaxSecs)}
              <!-- svelte-ignore a11y_no_static_element_interactions -->
              <div
                class="ripple-slot"
                class:active={rippleSlots.length > 1 && rippleActiveIdx === idx}
                class:dropping={rippleDropIdx === idx}
                onpointerdown={() => (rippleActiveIdx = idx)}
                onfocusin={() => (rippleActiveIdx = idx)}
                ondragover={(event) => {
                  event.preventDefault();
                  rippleDropIdx = idx;
                }}
                ondragleave={() => {
                  if (rippleDropIdx === idx) {
                    rippleDropIdx = null;
                  }
                }}
                ondrop={(event) => onRippleSlotDrop(idx, event)}
              >
                <div class="ripple-slot-head">
                  <label class="direct-time">
                    <span class="ripple-slot-name">アンカー {idx + 1}</span>
                    <input
                      type="number"
                      class="direct-secs"
                      min="0"
                      max={directMaxSecs}
                      step="0.1"
                      aria-label={`アンカー ${idx + 1} の時刻（秒）`}
                      disabled={rippleBusy}
                      value={slot.timeText}
                      onfocus={() => (rippleActiveIdx = idx)}
                      oninput={(event) => {
                        slot.timeManual = true;
                        slot.timeText = event.currentTarget.value;
                        rippleError = null;
                      }}
                    />
                    <span class="direct-loc">秒・{frame}f</span>
                  </label>
                  {#if idx === 1}
                    <button
                      class="icon-btn direct-close"
                      type="button"
                      aria-label="アンカー 2 を外す"
                      title="アンカー 2 を外す"
                      disabled={rippleBusy}
                      onclick={(event) => {
                        event.stopPropagation();
                        removeRippleAnchor(idx);
                      }}
                    >
                      <Icon name="x" />
                    </button>
                  {/if}
                </div>
                {#if slot.source !== null && slot.previewUrl}
                  <div class="ripple-picked">
                    <img
                      class="ripple-picked-thumb"
                      src={slot.previewUrl}
                      alt={slot.label || `アンカー ${idx + 1}`}
                    />
                    <span class="ripple-picked-label" title={slot.label}
                      >{slot.label}</span
                    >
                    <button
                      class="btn ripple-pick-btn"
                      type="button"
                      disabled={rippleBusy}
                      onclick={(event) => {
                        event.stopPropagation();
                        openRippleFilePicker(idx);
                      }}
                    >
                      変更
                    </button>
                    <button
                      class="icon-btn direct-close"
                      type="button"
                      aria-label={`アンカー ${idx + 1} の画像を消す`}
                      title="画像を消す"
                      disabled={rippleBusy}
                      onclick={(event) => {
                        event.stopPropagation();
                        clearRippleSlot(idx);
                      }}
                    >
                      <Icon name="x" />
                    </button>
                  </div>
                {:else}
                  <div class="ripple-pick-row">
                    {#each rippleStills as cand (cand.job.id)}
                      <button
                        class="ripple-chip"
                        class:from-source={cand.fromSource}
                        type="button"
                        disabled={rippleBusy}
                        title={cand.suggestedTimeSecs !== null
                          ? `${cand.label}（${cand.suggestedTimeSecs.toFixed(1)}秒のコマ）`
                          : cand.label}
                        onclick={(event) => {
                          event.stopPropagation();
                          pickRippleStill(idx, cand);
                        }}
                      >
                        <img
                          class="ripple-chip-thumb"
                          src={cand.thumbUrl}
                          alt=""
                        />
                        <span class="ripple-chip-text">{cand.label}</span>
                        {#if cand.suggestedTimeSecs !== null}
                          <span class="ripple-chip-at"
                            >{cand.suggestedTimeSecs.toFixed(1)}秒</span
                          >
                        {/if}
                      </button>
                    {/each}
                    <button
                      class="btn ripple-pick-btn"
                      type="button"
                      disabled={rippleBusy}
                      onclick={(event) => {
                        event.stopPropagation();
                        openRippleFilePicker(idx);
                      }}
                    >
                      <Icon name="image-plus" />
                      <span>PNG を選ぶ</span>
                    </button>
                  </div>
                {/if}
              </div>
            {/each}
          </div>
          <div class="ripple-foot">
            {#if rippleSlots.length < 2}
              <button
                class="btn direct-add"
                type="button"
                disabled={rippleBusy}
                title="2 枚目のアンカー静止画を足す（5.8 秒以内）"
                onclick={addRippleAnchor}
              >
                ＋ アンカー 2
              </button>
            {/if}
            <input
              type="text"
              class="ripple-note"
              bind:value={rippleNote}
              disabled={rippleBusy}
              aria-label="コマ編集のメモ"
              placeholder="メモ（任意・例: 赤ジャケット）"
            />
            <button
              class="btn direct-go ripple-go"
              type="button"
              disabled={rippleBusy || rippleValidation !== null}
              onclick={() => void submitRipple()}
            >
              {#if rippleBusy}
                <span class="spinner" aria-hidden="true"></span>
                <span>送信中…</span>
              {:else}
                <span>動画へ反映</span>
              {/if}
            </button>
          </div>
          {#if rippleError || rippleSpanError}
            <p class="direct-err" role="alert">
              {rippleError ?? rippleSpanError}
            </p>
          {/if}
        </div>
      {/if}

      {#if job.source}
        <div class="provenance" role="group" aria-label="元の動画">
          <span class="prov-label">元の動画</span>
          {#if sourceJob && onopenjob}
            <button
              class="prov-link"
              type="button"
              onclick={() => onopenjob(sourceJob.id)}
            >
              <Icon name="film" />
              <span class="prov-title"
                >{sourceJob.instruction ||
                  sourceJob.setting ||
                  "元の動画"}</span
              >
              <span class="prov-meta">
                テイク {job.source.take}{job.source.time_secs !== undefined
                  ? `・${job.source.time_secs.toFixed(1)}秒`
                  : ""}
              </span>
              {#if sourceJob.archived}
                <span class="prov-tag">保管庫</span>
              {/if}
              <span class="prov-cta">元の動画を開く</span>
            </button>
          {:else}
            <span class="prov-missing"
              >削除済み（テイク {job.source.take}）</span
            >
          {/if}
        </div>
      {/if}

      {#if derivedJobs.length > 0 && onopenjob}
        <div class="provenance" role="group" aria-label="この動画から作った KF">
          <span class="prov-label">作成した KF（{derivedJobs.length}）</span>
          <div class="prov-list">
            {#each derivedJobs as kf (kf.id)}
              <button
                class="prov-chip"
                class:confirmed={isMilestone(kf)}
                type="button"
                onclick={() => onopenjob(kf.id)}
              >
                <Icon
                  name={kf.kind === "video"
                    ? "film"
                    : isMilestone(kf)
                      ? "star-filled"
                      : "image"}
                />
                <span class="prov-title"
                  >{kf.instruction || (kf.ripple ? "コマ編集" : "")}</span
                >
              </button>
            {/each}
          </div>
        </div>
      {/if}

      {#snippet pick(take: Take)}
        {@const name = nameOf(take)}
        {@const badges = takeBadges(take)}
        <label
          class="pick"
          class:stopping={take.stopping}
          title={take.upscale_preset
            ? `${name}・${take.upscale_preset}（${takeHint(take, offered(take))}）`
            : `${name}（${takeHint(take, offered(take))}）`}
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
            {#each badges as badge (badge)}
              <span class="pill-tag" aria-hidden="true">{badge}</span>
            {/each}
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

      <!-- 2. Takes & extra-take card -->
      {#if !isImportedKeyframe || several}
        <section class="detail-card takes-card" aria-label="テイク一覧">
          <div class="card-head">
            <h3 class="card-title">テイク一覧</h3>
            <span class="card-meta">
              完了 {doneCount} / 全 {job.takes.length} テイク
            </span>
          </div>
          <div class="takes-row">
            <div class="takes grouped" role="group" aria-label="テイク">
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
          </div>

          {#if !isImportedKeyframe && !templated}
            <div class="reroll-bar" role="group" aria-label="追加テイク">
              <span class="reroll-label">
                <span>追加撮影</span>
                {#if rerollQualityText}
                  <span class="reroll-quality">{rerollQualityText}</span>
                {/if}
              </span>
              <button
                class="reroll-btn"
                type="button"
                disabled={!atOffered}
                title={atOffered
                  ? "同じモデル・同じ品質でもう 1 テイク撮る"
                  : `追加テイク（${UNOFFERED}）`}
                onclick={() =>
                  onagain(
                    takeModel(job, at)?.name ?? null,
                    takeQualityOpts(job, at, 1),
                  )}
              >
                ＋1
              </button>
              <button
                class="reroll-btn"
                type="button"
                disabled={!atOffered}
                title={atOffered
                  ? "同じモデル・同じ品質で 3 テイクまとめて撮る"
                  : `追加テイク（${UNOFFERED}）`}
                onclick={() =>
                  onagain(
                    takeModel(job, at)?.name ?? null,
                    takeQualityOpts(job, at, 3),
                  )}
              >
                ＋3
              </button>
              {#if others.length > 1}
                <button
                  class="reroll-btn"
                  type="button"
                  title="全モデルで 1 巡ずつ（同じ品質のまま）追加する"
                  onclick={() => onwith(others, takeQualityOpts(job, at, 1))}
                >
                  全モデル ＋1 巡
                </button>
                <button
                  class="reroll-btn"
                  type="button"
                  aria-haspopup="menu"
                  aria-expanded={models !== null}
                  bind:this={another}
                  onclick={toggleModels}
                >
                  <Icon name="layers" />
                  <span>別モデル</span>
                </button>
              {/if}
            </div>
          {/if}
        </section>
      {/if}

      <!-- 3. Prompt, composition & technical details card -->
      <section class="detail-card prompt-card" aria-label="撮影指示・構成">
        <div class="card-head">
          <h3 class="card-title">撮影指示・構成</h3>
          <span class="card-meta">seed {at.seed}</span>
        </div>

        {#if standing.text}
          <div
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
          </div>
        {/if}

        <div class="prompt-body">
          {#if steps.length === 1 && job.setting}
            <p class="words"><span class="part">設定</span>{job.setting}</p>
            {#if job.instruction}
              <p class="words">
                <span class="part">タイムライン</span>{job.instruction}
              </p>
            {/if}
          {:else if steps.length === 1}
            <p class="words">
              {job.instruction ||
                job.setting ||
                (isImportedKeyframe ? "画像から追加したキーフレーム" : "")}
            </p>
          {:else}
            <ol class="words steps">
              {#each steps as step, k (k)}
                <li>{step.instruction || "（設定画だけ）"}</li>
              {/each}
            </ol>
          {/if}
        </div>

        {#if pictures.length > 0 || (job.ripple?.anchors.length ?? 0) > 0}
          <div class="used-row">
            {#each pictures as picture (picture.file)}
              <figure class="used-item">
                <img
                  class="used"
                  src={`/api/jobs/${job.id}/pictures/${thumbName(picture.file)}`}
                  alt={picture.label}
                  title={picture.label}
                />
                <figcaption>{picture.label}</figcaption>
              </figure>
            {/each}
            {#each job.ripple?.anchors ?? [] as anchor, k (anchor.file)}
              {@const label = `アンカー ${k + 1}（${anchor.time_secs.toFixed(1)}秒・${anchor.frame}f）`}
              <figure class="used-item">
                <img
                  class="used"
                  src={`/api/jobs/${job.id}/pictures/${thumbName(anchor.file)}`}
                  alt={label}
                  title={label}
                />
                <figcaption>{label}</figcaption>
              </figure>
            {/each}
          </div>
        {/if}

        {#if job.failure || job.prompt || (job.clip_prompts?.length ?? 0) > 0 || (job.refmods?.length ?? 0) > 0 || (job.loras?.length ?? 0) > 0 || job.control_video || (job.ref_videos?.length ?? 0) > 0 || job.bgm || job.speech || with_ || several}
          <details class="tech-details">
            <summary>詳しく</summary>
            {#if job.failure && !several}
              <p class="reason">{job.failure.message}</p>
            {/if}
            {#if steps.length > 1}
              {#each steps as step, k (k)}
                <p class="said">
                  {k + 1} 行目{stepModels[k] ? `（${stepModels[k]}）` : ""}
                </p>
                {#if step.prompt}
                  <pre>{step.prompt}</pre>
                {/if}
              {/each}
              {#if still && midway.length > 0}
                <div class="midway">
                  {#each midway as url, k (url)}
                    <a href={url} target="_blank" rel="noopener">
                      <img src={url} alt={`${k + 1} 行目で出来た絵`} />
                    </a>
                  {/each}
                </div>
              {/if}
            {:else if !still && job.clip_prompts && job.clip_prompts.length > 1}
              {#each job.clip_prompts as clipPrompt, k (k)}
                <p class="said">クリップ {k + 1}</p>
                <pre>{clipPrompt}</pre>
              {/each}
            {:else}
              {#if job.prompt}
                <pre>{job.prompt}</pre>
              {/if}
            {/if}
            {#if several}
              <div class="lines">
                {#each job.takes as take (take.n)}
                  <p class="meta">{takeLine(take, modelName(take))}</p>
                {/each}
              </div>
            {:else if tookLine(at)}
              <p class="lines meta">{tookLine(at)}</p>
            {/if}
            {#if job.background && job.background !== "scene"}
              <p class="lines meta">背景：{backgroundLabel(job.background)}</p>
            {/if}
            {#if job.refmods && job.refmods.length > 0}
              <p class="lines meta">RefMod：{job.refmods.join("・")}</p>
            {/if}
            {#if job.loras && job.loras.length > 0}
              <p class="lines meta">LoRA：{job.loras.join("・")}</p>
            {/if}
            {#if job.control_video}
              <p class="lines meta">
                お手本動画：<a
                  href={`/api/jobs/${job.id}/control`}
                  target="_blank"
                  rel="noopener"
                  >{job.control_video.name ?? job.control_video.file}</a
                >（{job.control_video.frames}f・強度 {job.control_video
                  .strength}）
              </p>
            {/if}
            {#if job.ref_videos && job.ref_videos.length > 0}
              <p class="lines meta">
                参照動画：{#each job.ref_videos as rv, idx (rv.file)}{#if idx > 0}・{/if}<a
                    href={jobRefVideoUrl(job.id, idx + 1)}
                    target="_blank"
                    rel="noopener"
                    >&lt;Video {idx + 1}&gt; {rv.name ?? rv.file}</a
                  >（{rv.frames}f{rv.use_audio ? "・音声あり" : ""}）{/each}
              </p>
            {/if}
            {#if job.bgm}
              <p class="lines meta">
                BGM：<a
                  href={`/api/jobs/${job.id}/bgm`}
                  target="_blank"
                  rel="noopener">{job.bgm.name ?? job.bgm.file}</a
                >{job.bgm.start_secs && job.bgm.start_secs > 0
                  ? `（開始 ${job.bgm.start_secs} 秒）`
                  : ""}
              </p>
            {/if}
            {#if job.speech}
              <div class="lines speech-detail">
                <p class="meta speech-meta">
                  セリフ音声：<a
                    href={jobSpeechUrl(job.id)}
                    target="_blank"
                    rel="noopener">{formatSpeechLabel(job.speech)}</a
                  >
                </p>
                <!-- svelte-ignore a11y_media_has_caption -->
                <audio
                  class="speech-audio"
                  controls
                  preload="none"
                  src={jobSpeechUrl(job.id)}
                ></audio>
              </div>
            {/if}
            {#if with_}
              <p class="lines meta made">{with_}</p>
            {/if}
          </details>
        {/if}
      </section>
    </div>
  </div>

  {#if menu && menuTake}
    <Menu
      label={`テイク ${menuTake.n}`}
      x={menu.x}
      y={menu.y}
      items={menuItems(menuTake)}
      onclose={closeMenu}
    />
  {/if}
  {#if models}
    <Menu
      label="別のモデルで作る"
      x={models.x}
      y={models.y}
      items={modelItems}
      onclose={closeModels}
    />
  {/if}
  {#if jobMenu}
    <Menu
      label="この仕事のメニュー"
      x={jobMenu.x}
      y={jobMenu.y}
      items={jobMenuItems}
      onclose={closeJobMenu}
    />
  {/if}
  {#if depositing}
    <Deposit
      handed={depositing.handed}
      preview={depositing.preview}
      what={depositing.what}
      onclose={closeDeposit}
    />
  {/if}
  {#if refining !== null}
    {@const target = job.takes.find((take) => take.n === refining) ?? at}
    <RefineModal
      steps={takeModel(job, target)?.steps ?? 8}
      preset={isRoughVideo(job) ? shelf.roughUpscale : shelf.cutUpscale}
      onrun={(choice) => {
        const n = refining;
        refining = null;
        if (n === null) {
          return;
        }
        if (choice.steps) {
          onrefine(n, choice.upscale ? { upscale: true } : undefined);
        } else if (choice.upscale) {
          onupscale(n);
        }
      }}
      onclose={() => (refining = null)}
    />
  {/if}
</section>

<style lang="sass">
  .detail
    display: flex
    flex-direction: column
    flex-shrink: 0
    gap: var(--sp-3)
    min-width: 0

  .detail-head
    display: flex
    align-items: center
    gap: var(--sp-2)
    min-height: 40px
    padding: 0 0 var(--sp-2)
    border-bottom: 1px solid var(--c-border-subtle)

    .meta
      min-width: 0
      overflow: hidden
      text-overflow: ellipsis
      white-space: nowrap

  .detail-stage-tabs
    display: inline-flex
    flex-shrink: 0
    align-items: center

  .role-chip
    flex-shrink: 0
    padding: 2px 9px
    border: 1px solid var(--c-border)
    border-radius: var(--radius-full)
    background: var(--c-surface-raised)
    color: var(--c-muted)
    font-size: var(--fs-xs)
    font-weight: 600
    white-space: nowrap

    &.primary
      border-color: var(--c-accent)
      background: var(--c-accent-subtle)
      color: var(--c-accent-ink)

    &.archive-chip
      border: 1px solid var(--c-border)
      background: var(--c-surface)
      color: var(--c-muted)

  .nav-btns
    display: flex
    flex-shrink: 0
    align-items: center
    gap: 4px
    margin-left: auto

    .head-btn
      width: 30px
      height: 30px
      border: 1px solid var(--c-border)
      background: var(--c-surface-raised)
      color: var(--c-muted)

      &:hover:not(:disabled)
        color: var(--c-on-surface)
        background: var(--c-hover-1)

      &:disabled
        opacity: 0.4
        cursor: default

  p
    margin: 0

  .words
    overflow-wrap: anywhere
    font-size: var(--fs-sm)
    line-height: 1.55

  .part
    display: inline-block
    margin-right: 6px
    padding: 0 6px
    border: 1px solid var(--c-border)
    border-radius: 4px
    background: var(--c-surface)
    color: var(--c-muted)
    font-size: 11px
    font-weight: 600
    line-height: 1.55
    vertical-align: baseline

  .steps
    margin: 0
    padding-left: 1.5em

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
      color: var(--c-accent-ink)

    &.danger
      color: var(--c-danger)

  .stop-btn
    display: inline-flex
    flex-shrink: 0
    align-items: center
    gap: var(--sp-1)
    min-height: 30px
    padding: 2px var(--sp-2)
    margin-right: var(--sp-1)
    font-size: var(--fs-xs)
    color: var(--c-danger)
    white-space: nowrap

  .detail-main
    display: flex
    flex-direction: column
    gap: var(--sp-3)
    min-width: 0

  .media-col
    display: flex
    flex-direction: column
    gap: var(--sp-2)
    min-width: 0

  .media-pane
    position: relative
    min-width: 0
    border: 1px solid var(--c-border)
    border-radius: var(--radius-lg)
    overflow: hidden
    background: #0b0e10

  .media-overlay
    position: absolute
    top: 10px
    left: 10px
    right: 150px
    z-index: 2
    display: flex
    align-items: center
    gap: var(--sp-2)
    pointer-events: none

  .media-chip
    display: inline-flex
    align-items: center
    gap: 5px
    max-width: 100%
    padding: 3px 10px
    border: 1px solid rgba(255, 255, 255, 0.14)
    border-radius: var(--radius-full)
    background: rgba(11, 14, 16, 0.78)
    color: #e8eef2
    font-size: var(--fs-xs)
    font-weight: 500
    font-variant-numeric: tabular-nums
    white-space: nowrap
    overflow: hidden
    text-overflow: ellipsis

  .media-dot
    width: 6px
    height: 6px
    border-radius: var(--radius-full)
    background: var(--c-accent)
    flex-shrink: 0

  .media-sep
    opacity: 0.5

  .media-model
    overflow: hidden
    text-overflow: ellipsis

  .overlay-btn
    position: absolute
    top: 10px
    right: 10px
    z-index: 3
    display: inline-flex
    align-items: center
    gap: 5px
    height: 28px
    padding: 0 10px
    border: 1px solid rgba(255, 255, 255, 0.18)
    border-radius: var(--radius-sm)
    background: rgba(11, 14, 16, 0.8)
    color: #e8eef2
    font-family: inherit
    font-size: var(--fs-xs)
    font-weight: 500
    cursor: pointer
    white-space: nowrap

    &:hover:not(:disabled)
      background: rgba(29, 34, 39, 0.92)
      border-color: var(--c-accent)

    &:disabled
      background: rgba(11, 14, 16, 0.72)
      border-color: rgba(255, 255, 255, 0.14)
      color: rgba(232, 238, 242, 0.55)
      cursor: default

    &[aria-pressed="true"]
      border-color: var(--c-accent)
      color: #67d9c2

    &.in-grid
      top: 5px
      right: 112px
      background: var(--c-surface-raised)
      border-color: var(--c-accent)
      color: var(--c-accent-ink)
      color: var(--c-accent-ink)

  .frame-strip
    display: flex
    flex-wrap: wrap
    align-items: center
    gap: 6px
    padding: 8px 10px
    border: 1px solid var(--c-border)
    border-radius: var(--radius-md)
    background: var(--c-surface-raised)

  .strip-btn
    min-height: 32px
    padding: 4px 10px
    font-size: var(--fs-xs)
    white-space: nowrap

  .strip-right
    margin-left: auto

  .detail.wide
    height: 100%
    min-height: 0
    gap: var(--sp-2)
    overflow: hidden

    .detail-head
      flex-shrink: 0
      padding-bottom: var(--sp-2)

    .detail-main
      display: grid
      grid-template-columns: minmax(0, 1fr) clamp(340px, 32vw, 432px)
      grid-template-rows: minmax(0, 1fr)
      flex: 1 1 0
      min-height: 0
      align-items: stretch
      gap: var(--sp-3)
      overflow: hidden

    .media-col
      display: flex
      flex-direction: column
      min-height: 0
      height: 100%
      overflow: hidden

    .media-pane
      display: flex
      flex-direction: column
      justify-content: center
      flex: 1 1 0
      min-height: 0
      overflow: hidden
      background: #0b0e10

    .media-pane > video
      width: 100%
      height: 100%
      max-height: 100%
      aspect-ratio: auto
      object-fit: contain

    .frame-strip
      flex-shrink: 0

    .still
      display: flex
      align-items: center
      justify-content: center
      width: 100%
      height: 100%
      min-height: 0
      overflow: hidden

      img
        width: 100%
        height: 100%
        max-height: 100%
        object-fit: contain

    .aside
      width: 100%
      height: 100%
      min-height: 0
      overflow-y: auto
      background: var(--c-surface)

    .room
      height: 100%
      max-height: 100%
      aspect-ratio: auto

    .frames-wrap
      height: 100%
      min-height: 0
      overflow: hidden
      border-bottom: none

    .frames
      flex: 1 1 0
      min-height: 0
      max-height: none

    .body
      min-width: 0
      min-height: 0
      height: 100%
      max-height: none
      padding: 0 2px var(--sp-2) 0
      overflow-y: auto
      overscroll-behavior: contain

  video
    display: block
    width: 100%
    max-height: 44vh
    background: #0b0e10

    &.wide
      aspect-ratio: 16 / 9

    &.tall
      aspect-ratio: 9 / 16

    &.square
      aspect-ratio: 1

  .still
    display: block
    background: #0b0e10

    &.cutout
      background: repeating-conic-gradient(var(--c-surface) 0% 25%, var(--c-border) 0% 50%) 50% / 16px 16px

    img
      display: block
      width: 100%
      max-height: 44vh
      object-fit: contain

    &:focus-visible
      outline-offset: -2px

  .aside
    display: flex
    flex-direction: column
    gap: var(--sp-1)
    padding: var(--sp-3)

  .room
    justify-content: center
    align-items: center
    width: 100%
    max-height: 44vh
    background: var(--c-surface)

    &.wide
      aspect-ratio: 16 / 9

    &.tall
      aspect-ratio: 9 / 16

    &.square
      aspect-ratio: 1

  .frames-wrap
    display: flex
    flex-direction: column
    background: var(--c-surface)

  .frames-bar
    display: flex
    align-items: center
    justify-content: space-between
    gap: var(--sp-2)
    padding: var(--sp-1) var(--sp-2) var(--sp-1) var(--sp-3)
    border-bottom: 1px solid var(--c-border)
    background: var(--c-wash-raised)

  .frames-title
    color: var(--c-muted)
    font-size: var(--fs-xs)
    font-variant-numeric: tabular-nums

  .frames-close
    display: inline-flex
    align-items: center
    gap: var(--sp-1)
    min-height: 30px
    padding: var(--sp-1) var(--sp-2)
    font-size: var(--fs-xs)

  .frames
    display: grid
    grid-template-columns: repeat(auto-fill, minmax(max(104px, 30%), 1fr))
    align-content: start
    align-items: start
    gap: var(--sp-2)
    max-height: 46vh
    padding: var(--sp-2) var(--sp-3)
    overflow-y: auto
    overscroll-behavior: contain

    &.tall
      grid-template-columns: repeat(auto-fill, minmax(clamp(104px, 18%, 168px), 1fr))

    &.square
      grid-template-columns: repeat(auto-fill, minmax(clamp(104px, 22%, 200px), 1fr))

  .tile
    position: relative
    min-width: 0
    border: 2px solid transparent
    border-radius: var(--radius-sm)
    cursor: pointer
    user-select: none

    input
      position: absolute
      inset: 0
      width: 100%
      height: 100%
      margin: 0
      opacity: 0
      pointer-events: none
      scroll-margin: var(--sp-2)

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

  .body
    display: flex
    flex-direction: column
    gap: var(--sp-3)
    min-width: 0

  .detail-card
    display: flex
    flex-direction: column
    gap: var(--sp-2)
    padding: var(--sp-3)
    border: 1px solid var(--c-border)
    border-radius: var(--radius-lg)
    background: var(--c-surface-raised)
    min-width: 0

  .card-head
    display: flex
    align-items: center
    justify-content: space-between
    gap: var(--sp-2)
    min-height: 28px
    min-width: 0

  .card-title
    margin: 0
    color: var(--c-on-surface)
    font-size: var(--fs-sm)
    font-weight: 600
    line-height: 1.3

  .card-meta
    color: var(--c-muted)
    font-size: var(--fs-xs)
    font-variant-numeric: tabular-nums
    white-space: nowrap

  .adopted-chip
    display: inline-flex
    align-items: center
    gap: 4px
    height: 28px
    padding: 0 9px
    border: 1px solid var(--c-accent)
    border-radius: var(--radius-full)
    background: var(--c-accent-subtle)
    color: var(--c-accent-ink)
    font-size: var(--fs-xs)
    font-weight: 600
    font-variant-numeric: tabular-nums
    line-height: 1
    white-space: nowrap

  .compact
    height: 28px
    min-height: 28px
    padding: 0 10px
    font-size: var(--fs-xs)
    line-height: 1

  .decision-primary
    display: flex
    flex-wrap: wrap
    align-items: stretch
    gap: var(--sp-2)

  .cta-main
    flex: 1 1 180px
    min-height: 40px
    padding: 8px 16px
    font-size: var(--fs-sm)
    white-space: nowrap

  .cta-side
    flex: 0 0 auto
    min-height: 40px
    padding: 8px 14px
    font-size: var(--fs-sm)
    white-space: nowrap

  .decision-secondary
    display: flex
    flex-wrap: wrap
    align-items: center
    gap: 6px
    padding-top: var(--sp-1)
    border-top: 1px solid var(--c-border-subtle)

  .act-btn
    display: inline-flex
    align-items: center
    gap: 5px
    min-height: 32px
    padding: 4px 10px
    border: 1px solid var(--c-border)
    border-radius: var(--radius-sm)
    background: var(--c-surface)
    color: var(--c-on-surface)
    font-family: inherit
    font-size: var(--fs-xs)
    font-weight: 500
    text-decoration: none
    cursor: pointer
    white-space: nowrap

    &:hover:not(:disabled)
      background: var(--c-hover-1)

    &:disabled
      opacity: 0.45
      cursor: default

    &.active
      border-color: var(--c-accent)
      background: var(--c-accent-subtle)
      color: var(--c-accent-ink)

  .prompt-body
    display: flex
    flex-direction: column
    gap: 6px

  .tech-details
    padding-top: var(--sp-2)
    border-top: 1px solid var(--c-border-subtle)

  .direct-box
    display: flex
    flex-direction: column
    gap: var(--sp-2)
    padding: var(--sp-2) var(--sp-3)
    border: 1px solid var(--c-accent)
    border-radius: var(--radius-sm)
    background: var(--c-surface)

  .direct-head
    display: flex
    align-items: center
    justify-content: space-between
    gap: var(--sp-2)
    min-width: 0

  .direct-time
    display: inline-flex
    flex-wrap: wrap
    align-items: center
    gap: 6px
    min-width: 0
    color: var(--c-on-surface)
    font-size: var(--fs-xs)
    font-weight: 600

  .direct-secs
    width: 68px
    min-height: 30px
    padding: 2px 6px
    border: 1px solid var(--c-border)
    border-radius: var(--radius-sm)
    background: var(--c-surface-raised)
    color: var(--c-on-surface)
    font: inherit
    font-variant-numeric: tabular-nums

    &:focus-visible
      outline: 2px solid var(--c-accent)
      outline-offset: 1px

  .direct-loc
    color: var(--c-muted)
    font-variant-numeric: tabular-nums

  .direct-close
    width: 28px
    height: 28px
    flex-shrink: 0
    color: var(--c-muted)

  .direct-queue
    display: flex
    flex-wrap: wrap
    gap: 6px
    margin: 0
    padding: 0
    list-style: none

  .direct-chip
    display: inline-flex
    align-items: center
    gap: 6px
    max-width: 100%
    padding: 2px 6px 2px 8px
    border: 1px solid var(--c-border)
    border-radius: var(--radius-full)
    background: var(--c-surface-raised)
    font-size: var(--fs-xs)

  .direct-chip-at
    flex-shrink: 0
    color: var(--c-accent)
    font-weight: 600
    font-variant-numeric: tabular-nums

  .direct-chip-text
    min-width: 0
    overflow: hidden
    text-overflow: ellipsis
    white-space: nowrap

  .direct-chip-del
    display: inline-flex
    align-items: center
    justify-content: center
    width: 20px
    height: 20px
    padding: 0
    border: none
    border-radius: var(--radius-full)
    background: transparent
    color: var(--c-muted)
    cursor: pointer

    &:hover:not(:disabled)
      background: var(--c-hover-1)
      color: var(--c-on-surface)

  .direct-row
    display: flex
    flex-wrap: wrap
    align-items: center
    gap: 6px

  .direct-input
    flex: 1 1 200px
    min-width: 0
    min-height: 34px
    padding: 6px 10px
    border: 1px solid var(--c-border)
    border-radius: var(--radius-sm)
    background: var(--c-surface-raised)
    color: var(--c-on-surface)
    font: inherit
    font-size: var(--fs-sm)

    &:focus-visible
      outline: 2px solid var(--c-accent)
      outline-offset: 1px

  .direct-add
    flex-shrink: 0
    min-height: 34px
    padding: 4px 10px
    font-size: var(--fs-xs)
    white-space: nowrap

  .direct-foot
    display: flex
    flex-wrap: wrap
    align-items: center
    justify-content: space-between
    gap: var(--sp-2)

  .direct-seed
    display: inline-flex
    align-items: center
    gap: 6px
    color: var(--c-muted)
    font-size: var(--fs-xs)
    cursor: pointer
    user-select: none

    input
      margin: 0
      accent-color: var(--c-accent)

  .direct-actions
    display: inline-flex
    flex-wrap: wrap
    align-items: center
    gap: 6px
    margin-left: auto

  .direct-edit, .direct-go
    display: inline-flex
    align-items: center
    gap: 6px
    min-height: 32px
    padding: 4px 12px
    font-size: var(--fs-xs)
    white-space: nowrap

  .direct-go
    border-color: var(--c-accent)
    background: var(--c-accent-subtle)
    color: var(--c-accent-ink)
    font-weight: 600

    &:hover:not(:disabled)
      background: var(--c-hover-2)

    .spinner
      width: 12px
      height: 12px
      margin: 0
      border-color: currentColor
      border-top-color: transparent

  .direct-err
    color: var(--c-danger)
    font-size: var(--fs-xs)

  .ripple-box
    display: flex
    flex-direction: column
    gap: var(--sp-2)
    padding: var(--sp-2) var(--sp-3)
    border: 1px solid var(--c-accent)
    border-radius: var(--radius-sm)
    background: var(--c-surface)
    min-width: 0

  .ripple-title-row
    display: flex
    flex-wrap: wrap
    align-items: baseline
    gap: 6px
    min-width: 0

  .ripple-title
    color: var(--c-on-surface)
    font-size: var(--fs-sm)
    font-weight: 600

  .ripple-hint
    color: var(--c-muted)
    font-size: var(--fs-xs)

  .ripple-slots
    display: flex
    flex-direction: column
    gap: var(--sp-2)
    min-width: 0

  .ripple-slot
    display: flex
    flex-direction: column
    gap: 6px
    padding: var(--sp-2)
    border: 1px solid var(--c-border)
    border-radius: var(--radius-sm)
    background: var(--c-surface-raised)
    min-width: 0

    &.active
      border-color: var(--c-accent)

    &.dropping
      border-color: var(--c-accent)
      background: var(--c-accent-subtle)

  .ripple-slot-head
    display: flex
    align-items: center
    justify-content: space-between
    gap: var(--sp-2)
    min-width: 0

  .ripple-slot-name
    color: var(--c-on-surface)
    white-space: nowrap

  .ripple-pick-row
    display: flex
    flex-wrap: wrap
    align-items: center
    gap: 6px
    min-width: 0

  .ripple-chip
    display: inline-flex
    align-items: center
    gap: 6px
    max-width: 100%
    min-height: 32px
    padding: 2px 8px 2px 3px
    border: 1px solid var(--c-border)
    border-radius: var(--radius-sm)
    background: var(--c-surface)
    color: var(--c-on-surface)
    font-size: var(--fs-xs)
    cursor: pointer

    &:hover:not(:disabled)
      border-color: var(--c-accent)
      background: var(--c-accent-subtle)

    &.from-source
      border-color: color-mix(in srgb, var(--c-accent) 45%, var(--c-border))

    &:disabled
      opacity: 0.45
      cursor: default

  .ripple-chip-thumb
    width: 32px
    height: 24px
    flex-shrink: 0
    border-radius: 4px
    object-fit: cover
    background: var(--c-wash-base)

  .ripple-chip-text
    min-width: 0
    max-width: 14em
    overflow: hidden
    text-overflow: ellipsis
    white-space: nowrap

  .ripple-chip-at
    flex-shrink: 0
    color: var(--c-accent)
    font-weight: 600
    font-variant-numeric: tabular-nums

  .ripple-pick-btn
    display: inline-flex
    align-items: center
    gap: var(--sp-1)
    min-height: 32px
    padding: 2px 10px
    font-size: var(--fs-xs)
    white-space: nowrap

  .ripple-picked
    display: flex
    align-items: center
    gap: var(--sp-2)
    min-width: 0

  .ripple-picked-thumb
    width: 56px
    height: 38px
    flex-shrink: 0
    border: 1px solid var(--c-border)
    border-radius: var(--radius-sm)
    object-fit: cover
    background: var(--c-wash-base)

  .ripple-picked-label
    flex: 1 1 auto
    min-width: 0
    overflow: hidden
    color: var(--c-on-surface)
    font-size: var(--fs-xs)
    text-overflow: ellipsis
    white-space: nowrap

  .ripple-foot
    display: flex
    flex-wrap: wrap
    align-items: center
    gap: 6px
    min-width: 0

  .ripple-note
    flex: 1 1 160px
    min-width: 0
    min-height: 32px
    padding: 4px 10px
    border: 1px solid var(--c-border)
    border-radius: var(--radius-sm)
    background: var(--c-surface-raised)
    color: var(--c-on-surface)
    font: inherit
    font-size: var(--fs-xs)

    &:focus-visible
      outline: 2px solid var(--c-accent)
      outline-offset: 1px

  .ripple-go
    margin-left: auto

  .provenance
    display: flex
    flex-wrap: wrap
    align-items: center
    gap: 6px
    padding: 6px var(--sp-2)
    border: 1px solid var(--c-border)
    border-radius: var(--radius-sm)
    background: var(--c-surface)
    font-size: var(--fs-xs)

  .prov-label
    flex-shrink: 0
    color: var(--c-muted)
    font-weight: 600

  .prov-missing
    color: var(--c-muted)

  .prov-link, .prov-chip
    display: inline-flex
    align-items: center
    gap: 5px
    min-width: 0
    max-width: 100%
    padding: 2px 8px
    border: 1px solid var(--c-border)
    border-radius: var(--radius-full)
    background: var(--c-surface-raised)
    color: var(--c-on-surface)
    font-size: var(--fs-xs)
    cursor: pointer

    &:hover
      border-color: var(--c-accent)
      background: var(--c-accent-subtle)
      color: var(--c-accent)

  .prov-chip.confirmed
    border-color: var(--c-accent)
    color: var(--c-accent)

  .prov-title
    min-width: 0
    overflow: hidden
    text-overflow: ellipsis
    white-space: nowrap

  .prov-meta
    flex-shrink: 0
    color: var(--c-muted)
    font-variant-numeric: tabular-nums

  .prov-tag
    flex-shrink: 0
    padding: 0 5px
    border-radius: var(--radius-full)
    background: var(--c-wash-base)
    color: var(--c-muted)
    font-size: 11px

  .prov-cta
    flex-shrink: 0
    color: var(--c-accent)
    font-weight: 600

  .prov-list
    display: flex
    flex-wrap: wrap
    gap: 4px
    min-width: 0

  .reroll-bar
    display: flex
    flex-wrap: wrap
    align-items: center
    gap: 6px
    padding-top: var(--sp-2)
    border-top: 1px solid var(--c-border-subtle)

  .reroll-label
    display: inline-flex
    align-items: center
    gap: var(--sp-1)
    margin-right: var(--sp-1)
    color: var(--c-muted)
    font-size: var(--fs-xs)
    font-weight: 600
    white-space: nowrap

  .reroll-quality
    padding: 1px 6px
    border-radius: var(--radius-full)
    background: var(--c-accent-subtle)
    color: var(--c-accent-ink)
    font-size: 11px
    font-weight: 600

  .reroll-btn
    display: inline-flex
    align-items: center
    gap: var(--sp-1)
    min-height: 28px
    padding: 2px 10px
    border: 1px solid var(--c-border)
    border-radius: var(--radius-sm)
    background: var(--c-surface)
    color: var(--c-on-surface)
    font-family: inherit
    font-size: var(--fs-xs)
    font-weight: 500
    font-variant-numeric: tabular-nums
    cursor: pointer
    white-space: nowrap

    &:hover:not(:disabled)
      border-color: var(--c-accent)
      background: var(--c-accent-subtle)
      color: var(--c-accent-ink)

    &:disabled
      opacity: 0.45
      cursor: default

  .takes-row
    display: flex
    align-items: flex-start
    gap: var(--sp-2)

    .takes
      flex: 1
      min-width: 0

  .takes
    display: flex
    flex-direction: column
    align-items: flex-start
    gap: var(--sp-2)

  .group
    display: flex
    flex-wrap: wrap
    align-items: center
    gap: var(--sp-1) var(--sp-2)
    width: 100%
    min-width: 0
    max-width: 100%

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
    position: relative
    cursor: pointer
    user-select: none

    input
      position: absolute
      inset: 0
      width: 100%
      height: 100%
      margin: 0
      opacity: 0
      pointer-events: none
      scroll-margin: var(--sp-2)

    &:hover .pill
      background: var(--c-hover-1)

    input:checked + .pill
      border-color: var(--c-accent)
      background: var(--c-accent-subtle)

    input:focus-visible + .pill
      outline: 2px solid var(--c-accent)
      outline-offset: 2px

    &.stopping .pill
      opacity: 0.5

  .pill
    display: flex
    align-items: center
    justify-content: center
    gap: var(--sp-1)
    min-width: 34px
    height: 30px
    padding: 0 9px
    border: 1px solid var(--c-border)
    border-radius: var(--radius-sm)
    background: var(--c-surface)
    font-size: var(--fs-sm)
    font-variant-numeric: tabular-nums

    .spinner
      width: 12px
      height: 12px
      margin: 0

  .pill-tag
    color: var(--c-muted)
    font-size: 11px
    line-height: 1

  .sign-of
    display: flex
    font-size: var(--fs-xs)

    &.muted
      color: var(--c-muted)

    &.danger
      color: var(--c-danger)

  .adopted
    color: var(--c-accent)
    font-weight: 700

  .meta
    color: var(--c-muted)
    font-size: var(--fs-xs)
    font-variant-numeric: tabular-nums
    white-space: nowrap

  .made
    min-width: 0
    overflow-wrap: anywhere
    white-space: normal

  .used-row
    display: flex
    flex-wrap: wrap
    gap: var(--sp-2)
    margin-top: var(--sp-2)

  .used-item
    display: flex
    flex-direction: column
    align-items: center
    gap: 2px
    margin: 0

    figcaption
      color: var(--c-muted)
      font-size: 11px

  .used
    width: 56px
    height: 36px
    border: 1px solid var(--c-border)
    border-radius: var(--radius-sm)
    object-fit: cover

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
    white-space: pre-line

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

  .speech-detail
    display: flex
    flex-direction: column
    gap: var(--sp-1)

  .speech-meta
    margin: 0
    white-space: normal
    overflow-wrap: anywhere

  .speech-audio
    width: 100%
    max-width: 360px
    height: 32px
</style>
