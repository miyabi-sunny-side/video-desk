<script lang="ts">
  import { tick } from "svelte";

  import type { Info, Job, Take, TakeOptions } from "./api";
  import Icon from "./Icon.svelte";
  import Menu, { type MenuEntry } from "./Menu.svelte";
  import { menuOpener, middleClick } from "./press";
  import RefineModal from "./RefineModal.svelte";
  import { shelf } from "./shelf.svelte";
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
    hasPrev = false,
    hasNext = false,
    sourceJob = null,
    derivedJobs = [],
    onprev,
    onnext,
    onclose,
    onagain,
    onwith,
    onrefine,
    onfinish1mp,
    onupscale,
    onmilestone,
    onarchive,
    oncreatekeyframe,
    onopenjob,
    onrefineStill,
    ongachaFromStill,
    onorbitFromStill,
    oncopystyle,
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
    hasPrev?: boolean;
    hasNext?: boolean;
    /** Source video job referenced by `job.source`, if still present. */
    sourceJob?: Job | null;
    /** Keyframe candidates / confirmed KFs extracted from this video job. */
    derivedJobs?: Job[];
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
    /** 2x AI-upscale a finished video take with SeedVR2. */
    onupscale: (n: number) => void;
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
  const templated = $derived((job.templates?.length ?? 0) > 0);
  const isImportedKeyframe = $derived(
    still && job.raw && job.prompt === null && job.image_model === null,
  );
  const rerollOpts = $derived(takeQualityOpts(job, at, 1));
  const rerollQualityText = $derived(
    still ? null : rerollQualityLabel(rerollOpts),
  );
  const steps = $derived([
    { instruction: job.instruction, prompt: job.prompt, gist: job.gist },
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

  /** Captures either the current scrubbed frame or the last frame and drops it straight into 作業場 as a KF候補. */
  async function captureForKeyframe(kind: "current" | "last") {
    const source = grid ? tiles[at.n] : video;
    if (!source || creatingKf) {
      return;
    }
    creatingKf = true;
    try {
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
      if (file) {
        await oncreatekeyframe(file, { take: at.n, timeSecs, kind });
      }
    } finally {
      creatingKf = false;
    }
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
    <span class="meta">
      {when(job.created_unix, new Date(now * 1000))}・{still
        ? "静止画"
        : job.auto_seconds
          ? job.prompt || job.phase === "done"
            ? `${job.seconds} 秒（おまかせ）`
            : "おまかせ（選定中）"
          : `${job.seconds} 秒`}
    </span>
    <span class="role-chip" class:primary={keyframe || cutVideo}
      >{jobRoleLabel(job)}</span
    >
    {#if archived}
      <span class="role-chip archive-chip">保管庫</span>
    {/if}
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
        class="icon-btn"
        type="button"
        aria-label="前の仕事"
        title="前の仕事"
        disabled={!hasPrev}
        onclick={onprev}
      >
        <Icon name="chevron-left" />
      </button>
      <button
        class="icon-btn"
        type="button"
        aria-label="次の仕事"
        title="次の仕事"
        disabled={!hasNext}
        onclick={onnext}
      >
        <Icon name="chevron-right" />
      </button>
      <button
        class="icon-btn"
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
        class="icon-btn close-btn"
        type="button"
        aria-label="作成窓口へ戻る"
        title="作成窓口へ戻る"
        onclick={onclose}
      >
        <Icon name="x" />
      </button>
    </span>
  </div>

  <div class="prompt-head">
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
    {#if steps.length === 1 && job.setting}
      <p class="words"><span class="part">設定</span>{job.setting}</p>
      {#if job.instruction}
        <p class="words">
          <span class="part">タイムライン</span>{job.instruction}
        </p>
      {/if}
      {#if !anyMade && !finished && job.gist}
        <p class="gist">{job.gist}</p>
      {/if}
    {:else if steps.length === 1}
      <p class="words">
        {job.instruction ||
          job.setting ||
          (isImportedKeyframe ? "画像から追加したキーフレーム" : "")}
      </p>
      {#if !anyMade && !finished && job.gist}
        <p class="gist">{job.gist}</p>
      {/if}
    {:else}
      <ol class="words steps">
        {#each steps as step, k (k)}
          <li>{step.instruction || "（設定画だけ）"}</li>
        {/each}
      </ol>
    {/if}
  </div>

  <div class="detail-main">
    <div class="media-pane">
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
        <a class="still" href={made} target="_blank" rel="noreferrer">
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
        ></video>
      {:else if aside || (anyMade && several)}
        <div
          class={[
            "aside",
            anyMade && several && (still ? "room" : ["room", job.shape]),
          ]}
          style:aspect-ratio={anyMade && several && still && stillShape !== null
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

    <div class="body">
      <!-- 1. Extra-take strip (anchored right under media so spam-clicking never shifts vertically) -->
      {#if !isImportedKeyframe && !templated}
        <div class="reroll-bar" role="group" aria-label="追加テイク">
          <span class="reroll-label">
            <span>追加テイク</span>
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

      <!-- 2. Take-level actions (only for the currently displayed take) -->
      {#if anyMade}
        <div class="next-bar" role="group" aria-label="このテイクへの操作">
          {#if !still}
            <button
              class="act-btn adopt-btn"
              class:active={adoptedAt && atMade}
              type="button"
              disabled={!atMade || adoptedAt}
              title={atMade ? undefined : "出来たテイクで使えます"}
              onclick={() => onchoose(at.n)}
            >
              <Icon name="check" />
              <span>{adoptedAt && atMade ? "採用中" : "採用"}</span>
            </button>
            {#if settlable}
              <button
                class="act-btn"
                type="button"
                title="このテイクを本採用し、ほかのテイクを消す"
                onclick={() => onsettle(at.n)}
              >
                <span>本採用（他を消す）</span>
              </button>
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
                  title={`${(isRoughVideo(job) ? shelf.roughUpscale : shelf.cutUpscale) ?? "SeedVR2"} で解像度を 2 倍に高解像度化する`}
                  onclick={() => onupscale(at.n)}
                >
                  <Icon name="maximize-2" />
                  <span>2 倍化</span>
                </button>
              {/if}
            {/if}
            {#if cutVideo}
              <button
                class="act-btn"
                class:active={milestone}
                type="button"
                aria-pressed={milestone}
                title="この本動画カットを仕上げ完了にし、通し再生・書き出しの本命にする"
                onclick={toggleMilestone}
              >
                <Icon name={milestone ? "star-filled" : "star"} />
                <span>{milestone ? "カット OK 済み" : "カット OK"}</span>
              </button>
            {/if}
            <span class="kf-actions">
              <button
                class="act-btn"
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
              <button
                class="act-btn"
                class:focus-cta={!cutVideo}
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
            </span>
          {:else}
            <button
              class="act-btn"
              class:active={milestone}
              type="button"
              aria-pressed={milestone}
              title="この静止画を絵コンテの KF（キーフレーム）に採用する"
              onclick={toggleMilestone}
            >
              <Icon name={milestone ? "star-filled" : "star"} />
              <span>{milestone ? "KF 採用済み" : "KF に採用"}</span>
            </button>
            {#if several}
              <button
                class="act-btn adopt-btn"
                class:active={adoptedAt && atMade}
                type="button"
                disabled={!atMade || adoptedAt}
                title={atMade ? undefined : "出来たテイクで使えます"}
                onclick={() => onchoose(at.n)}
              >
                <Icon name="check" />
                <span>{adoptedAt && atMade ? "採用中" : "採用"}</span>
              </button>
            {/if}
            {#if settlable}
              <button
                class="act-btn"
                type="button"
                title="このテイクを本採用し、ほかのテイクを消す"
                onclick={() => onsettle(at.n)}
              >
                <span>本採用（他を消す）</span>
              </button>
            {/if}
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
            {#if atMade}
              <a
                class="act-btn"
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
                <Icon name={isMilestone(kf) ? "star-filled" : "image"} />
                <span class="prov-title">{kf.instruction}</span>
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

      <!-- 3. Takes strip + last-frames comparison grid toggle -->
      {#if !isImportedKeyframe || several}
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
          {#if !still}
            <button
              class="icon-btn frames-on"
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
            </button>
          {/if}
        </div>
      {/if}

      <!-- 4. Technical details & reference pictures (collapsed by default) -->
      {#if pictures.length > 0 || job.failure || job.prompt || (job.clip_prompts?.length ?? 0) > 0 || (job.refmods?.length ?? 0) > 0 || (job.loras?.length ?? 0) > 0 || job.control_video || job.bgm || job.gist || with_ || several}
        <details>
          <summary>詳しく</summary>
          {#if pictures.length > 0}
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
            </div>
          {/if}
          {#if job.failure && !several}
            <p class="reason">{job.failure.message}</p>
          {/if}
          {#if steps.length > 1}
            {#each steps as step, k (k)}
              <p class="said">
                {k + 1} 行目{stepModels[k]
                  ? `（${stepModels[k]}）`
                  : ""}{step.gist ? `：${step.gist}` : ""}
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
            {#if (finished || anyMade) && job.gist}
              <p class="said">{job.gist}</p>
            {/if}
            {#each job.clip_prompts as clipPrompt, k (k)}
              <p class="said">クリップ {k + 1}</p>
              <pre>{clipPrompt}</pre>
            {/each}
          {:else}
            {#if (finished || anyMade) && job.gist}
              <p class="said">{job.gist}</p>
            {/if}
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
          {#if with_}
            <p class="lines meta made">{with_}</p>
          {/if}
        </details>
      {/if}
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
    border: 1px solid var(--c-border)
    border-radius: var(--radius-md)
    background: var(--c-surface-raised)

  .detail-head
    display: flex
    align-items: center
    gap: var(--sp-1)
    min-height: 40px
    padding: var(--sp-1) var(--sp-2) var(--sp-1) var(--sp-3)
    border-bottom: 1px solid var(--c-border)
    border-radius: calc(var(--radius-md) - 1px) calc(var(--radius-md) - 1px) 0 0
    background: var(--c-wash-raised)

    .meta
      min-width: 0
      overflow: hidden
      text-overflow: ellipsis
      white-space: nowrap

  .role-chip
    flex-shrink: 0
    padding: 1px 7px
    border-radius: var(--radius-full)
    background: var(--c-wash-base)
    color: var(--c-muted)
    font-size: var(--fs-xs)
    font-weight: 600
    white-space: nowrap

    &.primary
      background: var(--c-accent-subtle)
      color: var(--c-accent)

    &.archive-chip
      border: 1px solid var(--c-border)
      background: var(--c-surface)
      color: var(--c-muted)

  .nav-btns
    display: flex
    flex-shrink: 0
    align-items: center
    gap: 2px
    margin-left: auto

    .icon-btn:disabled
      opacity: 0.4
      cursor: default

      &:hover
        background: transparent

  .prompt-head
    display: flex
    flex-direction: column
    gap: var(--sp-1)
    padding: var(--sp-2) var(--sp-3)
    border-bottom: 1px solid var(--c-border)

  p
    margin: 0

  .words
    overflow-wrap: anywhere
    font-size: var(--fs-md)
    line-height: 1.5

  .part
    margin-right: var(--sp-2)
    color: var(--c-muted)
    font-size: var(--fs-sm)

  .steps
    margin: 0
    padding-left: 1.5em

  .gist
    overflow-wrap: anywhere
    color: var(--c-muted)
    font-size: var(--fs-sm)
    white-space: pre-line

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

  .stop-btn
    display: inline-flex
    flex-shrink: 0
    align-items: center
    gap: var(--sp-1)
    min-height: 28px
    padding: 2px var(--sp-2)
    margin-right: var(--sp-1)
    font-size: var(--fs-xs)
    color: var(--c-danger)
    white-space: nowrap

  .detail-main
    display: flex
    flex-direction: column
    min-width: 0

  .media-pane
    min-width: 0

  .detail.wide
    height: 100%
    min-height: 0
    overflow: hidden

    .detail-head
      flex-shrink: 0

    .prompt-head
      flex-shrink: 0
      max-height: 16dvh
      overflow-y: auto

    .detail-main
      display: grid
      grid-template-columns: minmax(0, 1fr) clamp(320px, 32vw, 440px)
      grid-template-rows: minmax(0, 1fr)
      flex: 1 1 0
      min-height: 0
      align-items: stretch
      overflow: hidden

    .media-pane
      display: flex
      flex-direction: column
      justify-content: center
      min-height: 0
      height: 100%
      overflow: hidden
      background: #000

    .media-pane > video
      width: 100%
      height: 100%
      max-height: 100%
      aspect-ratio: auto
      object-fit: contain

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
      overflow-y: auto
      overscroll-behavior: contain
      border-left: 1px solid var(--c-border)

  video
    display: block
    width: 100%
    max-height: 42vh
    background: #000

    &.wide
      aspect-ratio: 16 / 9

    &.tall
      aspect-ratio: 9 / 16

    &.square
      aspect-ratio: 1

  .still
    display: block
    background: #000

    img
      display: block
      width: 100%
      max-height: 42vh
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
    max-height: 42vh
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
    border-bottom: 1px solid var(--c-border)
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
    padding: var(--sp-3)

  .next-bar
    display: flex
    flex-wrap: wrap
    align-items: center
    gap: 6px

  .kf-actions
    display: inline-flex
    flex-wrap: wrap
    align-items: center
    gap: 6px
    max-width: 100%

  .act-btn
    display: inline-flex
    align-items: center
    gap: var(--sp-1)
    min-height: 34px
    padding: var(--sp-1) 10px
    border: 1px solid var(--c-border)
    border-radius: var(--radius-sm)
    background: var(--c-surface)
    color: var(--c-on-surface)
    font-size: 13px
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
      color: var(--c-accent)

    &.focus-cta
      border-color: var(--c-accent)
      color: var(--c-accent)

    &.adopt-btn
      min-width: 86px
      justify-content: center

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
    padding: var(--sp-2)
    border: 1px solid var(--c-border)
    border-radius: var(--radius-sm)
    background: var(--c-surface)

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
    color: var(--c-accent)
    font-size: 11px
    font-weight: 600

  .reroll-btn
    display: inline-flex
    align-items: center
    gap: var(--sp-1)
    min-height: 30px
    padding: 2px 10px
    border: 1px solid var(--c-border)
    border-radius: var(--radius-full)
    background: var(--c-surface-raised)
    color: var(--c-on-surface)
    font-size: var(--fs-xs)
    font-weight: 500
    cursor: pointer
    white-space: nowrap

    &:hover:not(:disabled)
      border-color: var(--c-accent)
      background: var(--c-accent-subtle)
      color: var(--c-accent)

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

  .frames-on
    flex-shrink: 0
    margin-top: -2px
    color: var(--c-muted)

    &[aria-pressed="true"]
      background: var(--c-accent-subtle)
      color: var(--c-accent)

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
</style>
