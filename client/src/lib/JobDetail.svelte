<script lang="ts">
  import { tick } from "svelte";

  import AfterWindow from "./AfterWindow.svelte";
  import type { Info, Job, Kind, Take } from "./api";
  import { regain } from "./focus";
  import Icon from "./Icon.svelte";
  import Menu, { type MenuEntry } from "./Menu.svelte";
  import { menuOpener, middleClick } from "./press";
  import { shelf } from "./shelf.svelte";
  import TemplateWindow from "./TemplateWindow.svelte";
  import { unsavable } from "./templates";
  import {
    byModel,
    choices,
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
  import { canRefine, canUpscale, isMilestone, takeBadges } from "./workbench";

  let {
    job,
    info,
    now,
    usual,
    fps,
    ordering,
    hasPrev = false,
    hasNext = false,
    hasNextReview = false,
    onprev,
    onnext,
    onnextreview,
    onclose,
    onframe,
    oncorrect,
    onuse,
    onuseas,
    onagain,
    onwith,
    onrefine,
    onupscale,
    onmilestone,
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
    onordered,
  }: {
    job: Job;
    info: Info;
    now: number;
    usual: (made: Pick<Take, "model" | "image_model">) => number | null;
    fps: number;
    ordering: Kind;
    hasPrev?: boolean;
    hasNext?: boolean;
    hasNextReview?: boolean;
    onprev?: () => void;
    onnext?: () => void;
    onnextreview?: () => void;
    onclose: () => void;
    onframe: (to: Place, file: File) => void;
    /** 1-tap: capture frame and load directly into Still workbench as base image. */
    oncorrect: (file: File) => void;
    onuse: (to: Place, n: number) => void;
    /** 1-tap: load finished still take `n` into a specific kind & slot (`video` first/last, or `still` base). */
    onuseas: (kind: Kind, to: Place, n: number) => void;
    onagain: (model: string | null) => void;
    onwith: (models: string[]) => void;
    onrefine: (n: number) => void;
    onupscale: (n: number) => void;
    onmilestone: (next: boolean, chosen?: number) => void;
    onedit: () => void;
    oncancel: () => void;
    ondelete: () => void;
    ondiscard: () => void;
    onforget: (n: number) => void;
    onsettle: (n: number) => void;
    onchoose: (n: number) => void;
    onretake: (n: number) => void;
    onmove: () => void;
    onfollow: (file: File) => void;
    onordered: (job: Job) => void;
  } = $props();

  let viewing = $state<number | null>(null);
  let lastJobId = "";
  let cutting = $state(false);
  let using = $state(false);
  let menu = $state<{ n: number; x: number; y: number } | null>(null);
  let models = $state<{ x: number; y: number } | null>(null);
  let after = $state<{ file: File; n: number; of: number } | null>(null);
  let keeping = $state<Take | null>(null);
  let stillShape = $state<number | null>(null);

  // When switching to another job, reset view state to that job's default take.
  $effect(() => {
    const id = job.id;
    if (id !== lastJobId) {
      lastJobId = id;
      viewing = job.take;
      cutting = false;
      using = false;
      menu = null;
      models = null;
      after = null;
      keeping = null;
      stillShape = null;
    }
  });

  const standing = $derived(status(job, now, usual(job)));
  const several = $derived(job.takes.length > 1);
  const at = $derived(viewed(job, viewing));
  const atMade = $derived(hasMade(at));
  const milestone = $derived(isMilestone(job));
  const refinable = $derived(canRefine(job, at));
  const upscalable = $derived(canUpscale(job, at, info));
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
  const stills = $derived(info.image_models.length > 0);
  const templated = $derived((job.templates?.length ?? 0) > 0);
  const FIXED = "調整テンプレートの段はモデルと prompt が決まっています";
  const unkept = $derived(still ? unsavable(job, at) : null);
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
    const said = status({ ...at, kind: job.kind }, now, usual(at));
    const reason = at.failure?.message ?? null;
    return said.text || reason
      ? { text: said.text ? said : null, reason }
      : null;
  });
  const anyMade = $derived(job.takes.some(hasMade));
  const canStop = $derived(stoppable(job));
  let stopper = $state<HTMLButtonElement>();
  let detailEl = $state<HTMLElement | undefined>();

  $effect(() => {
    if (!canStop && stopper && document.activeElement === stopper) {
      regain(
        detailEl?.querySelector<HTMLElement>(".takes input:checked"),
        detailEl?.querySelector<HTMLElement>(".close-btn"),
      );
    }
  });

  function nameOf(take: Take): string {
    const said = status({ ...take, kind: job.kind }, now, usual(take)).text;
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
    viewing = n;
    cutting = false;
    using = false;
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
    menu = { n, x: rect.left, y: rect.bottom };
  }

  let another = $state<HTMLButtonElement | undefined>();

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

  const modelItems = $derived<MenuEntry[]>([
    ...others.map((name) => ({ text: name, onselect: () => onwith([name]) })),
    { separator: true },
    { text: "全部のモデルで作る", onselect: () => onwith(others) },
  ]);

  function closeMenu() {
    menu = null;
    back?.focus();
  }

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

  let uses = $state<HTMLElement | undefined>();

  async function toggleUse() {
    using = !using;
    if (using) {
      await tick();
      uses?.querySelector("button")?.focus();
    }
  }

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
  let time = $state(0);
  let duration = $state(0);
  const total = $derived(frameCount(duration, fps));
  const frame = $derived(frameAt(time, fps, total));

  function show(to: number) {
    if (video) {
      video.pause();
      video.currentTime = frameTime(Math.min(Math.max(to, 1), total), fps);
    }
  }

  async function toggleCut() {
    cutting = !cutting;
    if (cutting) {
      await tick();
      show(frame);
    }
  }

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

  const frames = $derived(lastFrames(job, info));
  const comparable = $derived(frames.length > 1);
  const grid = $derived(comparable && shelf.lastFrames && !cutting);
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

  /** Captures current frame (or last frame when grid/at start) and sends straight to Still workbench. */
  async function sendToCorrect() {
    const source = grid ? tiles[at.n] : video;
    if (!source) {
      return;
    }
    source.pause();
    await measured(source);
    if (grid || source.currentTime <= 0.01) {
      toEnd(source);
    }
    await settled(source);
    const of = frameCount(source.duration, fps);
    const n = frameAt(source.currentTime, fps, of);
    const file = await drawn(source, frameName(job.id, n));
    if (file) {
      oncorrect(file);
    }
  }

  async function openAfter() {
    const source = grid ? tiles[at.n] : video;
    if (!source) {
      return;
    }
    source.pause();
    await measured(source);
    if (grid) {
      toEnd(source);
    }
    await settled(source);
    const of = frameCount(source.duration, fps);
    const n = frameAt(source.currentTime, fps, of);
    const file = await drawn(source, frameName(job.id, n));
    if (file) {
      after = { file, n, of };
    }
  }

  async function follow() {
    const file = await lastFrame();
    if (file) {
      onfollow(file);
    }
  }

  function toggleFrames() {
    shelf.lastFrames = !shelf.lastFrames;
  }

  function toggleMilestone() {
    const next = !milestone;
    // Pinning an unadopted finished take to Milestone also adopts it in one tap.
    const adopt = next && atMade && job.chosen === null ? at.n : undefined;
    onmilestone(next, adopt);
  }
</script>

<section
  class="detail"
  aria-label="仕事の詳細"
  data-job={job.id}
  data-phase={job.phase}
  bind:this={detailEl}
>
  <div class="detail-head">
    <button
      class="btn quiet back-btn"
      type="button"
      onclick={onclose}
      aria-label="一覧へ戻る"
    >
      <Icon name="chevron-left" />
      <span>一覧</span>
    </button>
    <span class="meta">
      {when(job.created_unix, new Date(now * 1000))}・{still
        ? "静止画"
        : `${job.seconds} 秒`}
    </span>
    <span class="nav-btns">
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
      <p class="words">{job.instruction || job.setting}</p>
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

  {#if grid}
    <div class="frames-wrap">
      <div class="frames-bar">
        <span class="frames-title">最後のコマ一覧（{frames.length} 件）</span>
        <button
          class="btn quiet frames-close"
          type="button"
          onclick={toggleFrames}
        >
          <Icon name="x" />
          <span>動画に戻る</span>
        </button>
      </div>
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
        loading="lazy"
        onload={(event) => {
          const { naturalWidth, naturalHeight } =
            event.currentTarget as HTMLImageElement;
          stillShape = naturalHeight > 0 ? naturalWidth / naturalHeight : null;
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
  {:else if atMade}
    <!-- svelte-ignore a11y_media_has_caption -->
    <video
      class={job.shape}
      src={made}
      controls
      playsinline
      preload="metadata"
      bind:this={video}
      bind:currentTime={time}
      bind:duration
    ></video>
    {#if cutting}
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

  <div class="body">
    <!-- 1-tap Next-Stage Action Bar (kept mounted once any take finished so pills/foot never jump) -->
    {#if anyMade}
      <div class="next-bar" role="group" aria-label="次の工程">
        <button
          class="act-btn"
          class:active={adoptedAt && atMade}
          type="button"
          disabled={!atMade || adoptedAt}
          title={atMade ? undefined : "出来た候補で使えます"}
          onclick={() => onchoose(at.n)}
        >
          <Icon name="check" />
          <span>{adoptedAt && atMade ? "採用中" : "採用"}</span>
        </button>
        <button
          class="act-btn"
          class:active={milestone}
          type="button"
          aria-pressed={milestone}
          onclick={toggleMilestone}
        >
          <Icon name={milestone ? "star-filled" : "star"} />
          <span>マイルストーン</span>
        </button>
        {#if !still}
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
              title="SeedVR2 で解像度を 2 倍に高解像度化する"
              onclick={() => onupscale(at.n)}
            >
              <Icon name="maximize-2" />
              <span>2 倍化</span>
            </button>
          {/if}
          {#if stills}
            <button
              class="act-btn"
              type="button"
              disabled={!atMade}
              title={atMade
                ? "表示中（または最後）のコマを静止画補正の元画像へ送る"
                : "出来た候補で使えます"}
              onclick={() => void sendToCorrect()}
            >
              <Icon name="image-plus" />
              <span>静止画補正へ</span>
            </button>
          {/if}
          <button
            class="act-btn"
            type="button"
            disabled={!atMade}
            title={atMade
              ? "最後のコマを開始画にして次の動画を作る"
              : "出来た候補で使えます"}
            onclick={() => void follow()}
          >
            <Icon name="skip-forward" />
            <span>続きを作成</span>
          </button>
        {:else}
          <button
            class="act-btn"
            type="button"
            disabled={!atMade}
            title={atMade
              ? "この静止画を元画像にして、もう 1 段階補正する"
              : "出来た候補で使えます"}
            onclick={() => onuseas("still", "first", at.n)}
          >
            <Icon name="image-plus" />
            <span>もう 1 段補正</span>
          </button>
          <button
            class="act-btn"
            type="button"
            disabled={!atMade}
            title={atMade
              ? "この静止画を動画の開始画に入れて動画作成へ移る"
              : "出来た候補で使えます"}
            onclick={() => onuseas("video", "first", at.n)}
          >
            <Icon name="film" />
            <span>開始画に使う</span>
          </button>
          <button
            class="act-btn"
            type="button"
            disabled={!atMade}
            title={atMade
              ? "この静止画を動画の終了画に入れて動画作成へ移る"
              : "出来た候補で使えます"}
            onclick={() => onuseas("video", "last", at.n)}
          >
            <Icon name="film" />
            <span>終了画に使う</span>
          </button>
        {/if}
        {#if hasNextReview && onnextreview}
          <button
            class="act-btn next-review"
            type="button"
            onclick={onnextreview}
          >
            <span>次の選別へ</span>
            <Icon name="chevron-right" />
          </button>
        {/if}
      </div>
    {/if}

    {#snippet pick(take: Take)}
      {@const name = nameOf(take)}
      {@const badges = takeBadges(take)}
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

    <div class="foot">
      {#each pictures as picture (picture.file)}
        <img
          class="used"
          src={`/api/jobs/${job.id}/pictures/${thumbName(picture.file)}`}
          alt={picture.label}
          title={picture.label}
        />
      {/each}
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
          <button
            class="icon-btn"
            type="button"
            aria-label="調整テンプレートとして保存"
            title={unkept
              ? `調整テンプレートとして保存（${unkept}）`
              : "調整テンプレートとして保存"}
            disabled={unkept !== null}
            onclick={() => (keeping = at)}
          >
            <Icon name="bookmark" />
          </button>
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
          {#if stills}
            <button
              class="icon-btn"
              type="button"
              aria-label="後処理"
              title={atMade ? "後処理" : "後処理（出来た候補で使えます）"}
              aria-haspopup="dialog"
              disabled={!atMade}
              onclick={() => void openAfter()}
            >
              <Icon name="wand" />
            </button>
          {/if}
        {/if}
        <button
          class="icon-btn"
          type="button"
          aria-label="同じ内容でもう一度作る"
          title={atOffered
            ? "同じ内容でもう一度作る"
            : `同じ内容でもう一度作る（${UNOFFERED}）`}
          disabled={!atOffered}
          onclick={() =>
            onagain(templated ? null : (takeModel(job, at)?.name ?? null))}
        >
          <Icon name="refresh-cw" />
        </button>
        {#if others.length > 1}
          <button
            class="icon-btn"
            type="button"
            aria-label="別のモデルで作る"
            title={templated
              ? `別のモデルで作る（${FIXED}）`
              : "別のモデルで作る"}
            aria-haspopup="menu"
            aria-expanded={models !== null}
            disabled={templated}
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
          title={templated ? `直して作る（${FIXED}）` : "直して作る"}
          disabled={templated}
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
              {k + 1} 行目{stepModels[k]
                ? `（${stepModels[k]}）`
                : ""}{step.gist ? `：${step.gist}` : ""}
            </p>
            {#if step.prompt}
              <pre>{step.prompt}</pre>
            {/if}
          {/each}
          {#if midway.length > 0}
            <div class="midway">
              {#each midway as url, k (url)}
                <a href={url} target="_blank" rel="noopener">
                  <img src={url} alt={`${k + 1} 行目で出来た絵`} />
                </a>
              {/each}
            </div>
          {/if}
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
        {#if with_}
          <p class="lines meta made">{with_}</p>
        {/if}
      </details>
    {/if}
  </div>

  {#if menu && menuTake}
    <Menu
      label={`候補 ${menuTake.n}`}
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
  {#if after}
    <AfterWindow
      {job}
      frame={after}
      {onordered}
      onclose={() => (after = null)}
    />
  {/if}
  {#if keeping}
    <TemplateWindow
      label={job.label}
      asked={{ kind: "save", job, take: keeping }}
      onclose={() => (keeping = null)}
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
    gap: var(--sp-2)
    padding: var(--sp-1) var(--sp-2) var(--sp-1) var(--sp-3)
    border-bottom: 1px solid var(--c-border)
    border-radius: calc(var(--radius-md) - 1px) calc(var(--radius-md) - 1px) 0 0
    background: var(--c-wash-raised)

  .back-btn
    display: inline-flex
    align-items: center
    gap: var(--sp-1)
    padding: var(--sp-1) var(--sp-2)
    font-size: var(--fs-sm)

  @media (min-width: 800px)
    .back-btn
      display: none

  @media (max-width: 799.98px)
    .close-btn
      display: none

  .nav-btns
    display: flex
    align-items: center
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

  .cut
    display: flex
    flex-wrap: wrap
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
    gap: var(--sp-2)
    max-height: 46vh
    padding: var(--sp-2) var(--sp-3)
    overflow-y: auto
    overscroll-behavior: contain

  .tile
    position: relative
    min-width: 0
    border: 2px solid transparent
    border-radius: var(--radius-sm)
    cursor: pointer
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
    cursor: pointer
    white-space: nowrap

    &:hover:not(:disabled)
      background: var(--c-hover-1)

    &:disabled
      cursor: default

    &.active
      border-color: var(--c-accent)
      background: var(--c-accent-subtle)
      color: var(--c-accent)

    &.next-review
      border-color: var(--c-accent)
      color: var(--c-accent)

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
    flex-wrap: wrap
    align-items: center
    gap: var(--sp-1) var(--sp-2)

    &.grouped
      column-gap: var(--sp-4)

  .group
    display: flex
    flex-wrap: wrap
    align-items: center
    gap: var(--sp-1) var(--sp-2)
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
    cursor: pointer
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

  .foot
    display: flex
    flex-wrap: wrap
    align-items: center
    gap: var(--sp-2)
    padding-top: var(--sp-1)
    border-top: 1px solid var(--c-border)

  .meta
    color: var(--c-muted)
    font-size: var(--fs-xs)
    font-variant-numeric: tabular-nums
    white-space: nowrap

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

    .icon-btn:disabled, .icon-btn[aria-disabled="true"]
      opacity: 0.5
      cursor: default

      &:hover
        background: transparent

  .unseen
    visibility: hidden

  @media (max-width: 359.98px)
    .actions
      gap: 0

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
