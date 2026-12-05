<script lang="ts">
  import { tick, untrack } from "svelte";

  import {
    PAGE_VERSION,
    Refused,
    addTake,
    addTakes,
    cancelJob,
    chooseTake,
    cloneRefmod,
    deleteJob,
    deleteRefmod,
    deleteTake,
    fetchExport,
    fetchInfo,
    fetchJobs,
    fetchPicture,
    forgetExport,
    hearVersion,
    importAssetUrl,
    importKeyframe,
    moveJob,
    postOrder,
    putOrder,
    refineTake,
    removeBackgroundTake,
    retake,
    rippleTake,
    setArchived,
    setMilestone,
    settleOn,
    startExport,
    translateCue,
    updateRefmod,
    upscaleTake,
    type Asset,
    type CatalogVideo,
    type CatalogVideoRole,
    type Export,
    type Info,
    type Job,
    type Kind,
    type RefmodChangeResult,
    type RefmodItem,
    type RippleAnchorInput,
    type Shape,
    type Take,
    type TakeOptions,
  } from "../lib/api";
  import { browser } from "../lib/browser";
  import { formatDurationMs, type CatalogTab } from "../lib/catalog";
  import CatalogModal from "../lib/CatalogModal.svelte";
  import {
    applyCuesToJobPrompts,
    buildCueContext,
    directedOrderForm,
    mapTimeToClip,
    type DirectedCue,
  } from "../lib/cue";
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
  import { labelProblem } from "../lib/labels";
  import Menu, { type MenuEntry } from "../lib/Menu.svelte";
  import Modal from "../lib/Modal.svelte";
  import Picker from "../lib/Picker.svelte";
  import { closesStage, sequence, sources, taken } from "../lib/preview";
  import Preview from "../lib/Preview.svelte";
  import { suggestRefmodCopyName } from "../lib/refmod";
  import RefmodLibraryModal from "../lib/RefmodLibraryModal.svelte";
  import RefmodStudioModal from "../lib/RefmodStudioModal.svelte";
  import { navigate, router } from "../lib/router.svelte";
  import { routePath, type AppRoute } from "../lib/routes";
  import {
    applyRefmods,
    askPreview,
    exitPreview,
    findRefmodItem,
    refreshHold,
    refreshLabels,
    refreshRefmods,
    rememberRoute,
    shelf,
  } from "../lib/shelf.svelte";
  import { activeMakingCount } from "../lib/shell";
  import {
    createShortcutDispatcher,
    SHORTCUTS,
    type ShortcutAction,
    type ShortcutScope,
  } from "../lib/shortcuts";
  import Slot from "../lib/Slot.svelte";
  import {
    extractDialogueHint,
    formatSpeechBadge,
    formatSpeechLabel,
  } from "../lib/speech";
  import SpeechModal, { type SpeechPick } from "../lib/SpeechModal.svelte";
  import { heard } from "../lib/stale";
  import { refRow, sentAt } from "../lib/steps";
  import Steps from "../lib/Steps.svelte";
  import Storyboard from "../lib/Storyboard.svelte";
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
    withCharacter,
    BACKGROUND_OPTIONS,
    backgroundLabel,
    draftFrom,
    draftModels,
    emptyDraft,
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
    buildStoryboard,
    defaultQualityFor,
    derivedJobsOf,
    filterJobs,
    isArchived,
    isBridgingCut,
    isKeyframe,
    isMilestone,
    isRoughVideo,
    linkedCutsOf,
    normalizeModels,
    ORBIT_360_PROMPT,
    orbitSeconds,
    qualityLabel,
    qualityParams,
    REF_IMAGE_SIZE_OPTIONS,
    reorderKeyframeIds,
    ROUNDS_OPTIONS,
    STEPS_OPTIONS,
    submitLabel,
    toggleAllModels,
    toggleModel,
    viewCounts,
    type CreateMode,
    type ListView,
    type StageMode,
  } from "../lib/workbench";

  const POLL_MS = 1500;
  const RELOADED = "video-desk:reloaded-for";
  const IDLE_EVERY = 4;

  let {
    shortcutsOpen = false,
    ontoggleshortcuts,
    catalogOpen = false,
    onopencatalog,
    onclosecatalog,
    refmodLibraryOpen = false,
    onopenrefmodlibrary,
    oncloserefmodlibrary,
  }: {
    shortcutsOpen?: boolean;
    ontoggleshortcuts?: () => void;
    catalogOpen?: boolean;
    onopencatalog?: () => void;
    onclosecatalog?: () => void;
    refmodLibraryOpen?: boolean;
    onopenrefmodlibrary?: () => void;
    oncloserefmodlibrary?: () => void;
  } = $props();

  const SHAPES: { value: Shape; label: string }[] = [
    { value: "wide", label: "横 16:9" },
    { value: "tall", label: "縦 9:16" },
    { value: "square", label: "正方形" },
  ];

  const VIEW_TITLES: Record<ListView, string> = {
    storyboard: "絵コンテ",
    inbox: "選別待ち",
    all: "作業場",
    archive: "保管庫",
  };

  type PickTarget = Target | "keyframe";

  const info = $derived(shelf.info);
  let jobs = $state<Job[] | null>(null);
  let videos = $state<string[]>([]);
  let list = $state<JobList | undefined>();
  let detailView = $state<JobDetail | undefined>();
  const played = $derived(sequence(jobs ?? [], videos));
  const previewing = $derived(shelf.preview === shelf.current && jobs !== null);
  let player = $state<Preview | undefined>();
  let screen = $state<HTMLElement | undefined>();
  let onStage = $state<string | null>(null);
  let shelfBox = $state<HTMLElement | undefined>();
  let stuck = $state(0);

  // Director's Storyboard, triage filter, and explicit reorder mode state (initialized from URL route).
  let listView = $state<ListView>(router.route.view ?? "storyboard");
  let userPickedView = $state(router.route.view !== null);
  let reordering = $state(false);
  let selectedId = $state<string | null>(
    router.route.kind === "job" ? router.route.job : null,
  );
  let stageMode = $state<StageMode>(
    router.route.kind === "job" ? "detail" : "create",
  );

  const board = $derived(buildStoryboard(jobs ?? []));
  const counts = $derived(viewCounts(jobs ?? []));
  const visibleJobs = $derived(filterJobs(jobs ?? [], listView));
  const navJobs = $derived(
    listView === "storyboard"
      ? [
          ...board.entries.flatMap((entry) =>
            entry.cut ? [entry.keyframe, entry.cut] : [entry.keyframe],
          ),
          ...board.standaloneCuts,
        ]
      : visibleJobs,
  );
  const selectedJob = $derived(
    (jobs ?? []).find((one) => one.id === selectedId) ?? null,
  );
  const showingDetail = $derived(
    !previewing && stageMode === "detail" && selectedJob !== null,
  );
  const prevJobId = $derived(adjacentJobId(navJobs, selectedId, -1));
  const nextJobId = $derived(adjacentJobId(navJobs, selectedId, 1));
  const canReorder = $derived(
    (listView === "storyboard" && board.keyframeCount >= 2) ||
      (listView === "all" && visibleJobs.length >= 2),
  );

  const exportBlocked = $derived.by(() => {
    const label = shelf.labels?.find((label) => label.id === shelf.current);
    return label
      ? exportBlock(info, { ...label, videos: played.length })
      : null;
  });
  let orderProblem = $state<string | null>(null);
  let newer = $state<string | null>(null);
  let failed = $state(false);
  let exported = $state<Export | null>(null);
  let exportProblem = $state<string | null>(null);
  let draft = $state<Draft | null>(null);
  const stills = $derived((info?.image_models.length ?? 0) > 0);
  const controlnetOffered = $derived(Boolean(info?.controlnet));
  const voiceStudioOffered = $derived(Boolean(info?.voice_studio));
  const createMode = $derived<CreateMode>(
    draft?.mode === "keyframe" && stills
      ? "keyframe"
      : draft?.mode === "cut"
        ? "cut"
        : draft?.mode === "dance" && controlnetOffered
          ? "dance"
          : draft?.kind === "still" && stills
            ? "keyframe"
            : "gacha",
  );
  const still = $derived(createMode === "keyframe");
  const danceMode = $derived(createMode === "dance");
  const hasSpeech = $derived(
    !still && Boolean(draft?.speechFile || draft?.speechRef?.trim()),
  );
  const speechSummary = $derived(
    draft && hasSpeech
      ? formatSpeechLabel({
          character: draft.speechCharacter,
          text: draft.speechText,
          name: draft.speechLabel ?? draft.speechFile?.name,
          duration_secs: draft.speechDurationSecs,
        })
      : "",
  );
  const ordering = $derived<Kind>(still ? "still" : "video");
  const activeQuality = $derived(
    draft?.quality ?? defaultQualityFor(createMode),
  );
  const bridgeLabels = $derived.by(() => {
    if (createMode !== "cut" || !draft?.between) {
      return null;
    }
    const [fromId, toId] = draft.between;
    const fromIdx =
      board.entries.find((entry) => entry.keyframe.id === fromId)?.index ??
      null;
    const toIdx =
      board.entries.find((entry) => entry.keyframe.id === toId)?.index ?? null;
    return {
      from: fromIdx !== null ? `KF ${fromIdx}` : "開始 KF",
      to: toIdx !== null ? `KF ${toIdx}` : "終了 KF",
    };
  });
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
  const hasDraftInput = $derived(
    draft !== null && (!untouched(draft) || draft.between != null),
  );
  const viewTitle = $derived(VIEW_TITLES[listView]);
  const viewCountSummary = $derived(
    listView === "storyboard"
      ? `${board.keyframeCount} KF・${board.cutCount} カット`
      : `${visibleJobs.length} 件`,
  );
  const footerSummary = $derived.by(() => {
    if (!draft) {
      return "";
    }
    const rounds = draft.count ?? 1;
    const modelCount = Math.max(1, checkedModels.length);
    const total = modelCount * rounds;
    const firstModel = checkedModels[0] ?? "";
    const modelText =
      modelCount > 1 ? `${firstModel} 他 ${modelCount - 1} モデル` : firstModel;
    const unit = still ? "枚" : "テイク";
    const qualityText = still
      ? "1.0MP"
      : qualityLabel(activeQuality, draft.ref_image_size);
    return `${modelText} × ${rounds} ${still ? "枚" : "回"}（計 ${total} ${unit}・${qualityText}）`;
  });
  const defaultConditionNote = $derived(
    still
      ? "既定: 1.0MP 静止画"
      : `既定: ${info?.video_megapixels ?? 0.4}MP・${qualityLabel(activeQuality, draft?.ref_image_size)}`,
  );

  interface LabelWorkspace {
    draft: Draft;
    otherKindDraft: Draft | null;
    last: Last | null;
    problem: string | null;
    listView: ListView;
    userPickedView: boolean;
    stageMode: StageMode;
    selectedId: string | null;
  }

  let otherKindDraft: Draft | null = null;
  const workspaces = new Map<string, LabelWorkspace>();
  const shelfCollapsed = $derived(shelf.shelfCollapsed);
  let activeLabel = shelf.current;
  let loadedLabel: string | null = null;
  let reading = 0;
  let shown = 0;
  let pending = $state(0);
  const sending = $derived(pending > 0);
  let line: Promise<void> = Promise.resolve();
  let last: Last | null = null;
  let problem = $state<string | null>(null);
  let now = $state(Date.now() / 1000);
  let choosing = $state<PickTarget | null>(null);
  let chosenFor: PickTarget | null = null;
  let pickerOpen = $state(false);
  let deleting = $state<Job | null>(null);
  let settlingOn = $state<{ job: Job; n: number } | null>(null);
  let moving = $state<Job | null>(null);
  let moveProblem = $state<string | null>(null);
  let localCatalogOpen = $state(false);
  let catalogTab = $state<CatalogTab>("videos");
  let catalogRole = $state<CatalogVideoRole | "">("");
  const showingCatalog = $derived(catalogOpen || localCatalogOpen);
  let localRefmodLibraryOpen = $state(false);
  const showingRefmodLibrary = $derived(
    refmodLibraryOpen || localRefmodLibraryOpen,
  );
  let refmodMenu = $state<{ name: string; x: number; y: number } | null>(null);
  /** `null`: closed, `"create"`: new RefMod studio, string: editing existing RefMod name. */
  let studioRefmod = $state<null | "create" | string>(null);
  let renamingRefmod = $state<string | null>(null);
  let renameTarget = $state("");
  let renameBusy = $state(false);
  let renameError = $state<string | null>(null);
  let deletingRefmod = $state<string | null>(null);
  let deleteRefmodBusy = $state(false);
  let deleteRefmodError = $state<string | null>(null);
  let refmodsLoaded = false;
  const others = $derived(
    (shelf.labels ?? []).filter((label) => label.id !== shelf.current),
  );
  let fileInput = $state<HTMLInputElement | undefined>();
  let controlFileInput = $state<HTMLInputElement | undefined>();
  let refVideoFileInput = $state<HTMLInputElement | undefined>();
  let bgmFileInput = $state<HTMLInputElement | undefined>();
  let speechFileInput = $state<HTMLInputElement | undefined>();
  let speechModalOpen = $state(false);
  let speechPlaying = $state(false);
  let speechAudioEl: HTMLAudioElement | null = null;
  let words = $state<HTMLTextAreaElement | undefined>();
  let setting = $state<HTMLTextAreaElement | undefined>();
  let stageBox = $state<HTMLElement | undefined>();

  async function load() {
    const mine = ++reading;
    try {
      shelf.info ??= await fetchInfo();
      draft ??= emptyDraft(shelf.info);
      if (!refmodsLoaded) {
        refmodsLoaded = true;
        void refreshRefmods();
      }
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
        const firstLoad = jobs === null;
        jobs = list.jobs;
        videos = list.videos;
        exported = last;
        failed = false;
        // On first load: align listView to the URL-opened job if present, otherwise open 作業場 when no storyboard exists.
        if (firstLoad && !userPickedView && list.jobs.length > 0) {
          const openedJob =
            selectedId !== null
              ? (list.jobs.find((one) => one.id === selectedId) ?? null)
              : null;
          if (openedJob) {
            if (isArchived(openedJob)) {
              listView = "archive";
            } else if (isMilestone(openedJob)) {
              listView = "storyboard";
            } else {
              listView = "all";
            }
          } else {
            const initialCounts = viewCounts(list.jobs);
            if (initialCounts.storyboard === 0) {
              listView = "all";
            }
          }
        }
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

  function currentViewParam(): ListView | null {
    return userPickedView ? listView : null;
  }

  function nonPreviewRouteFor(
    label: string,
    mode: StageMode,
    jobId: string | null,
    view: ListView | null,
  ): AppRoute {
    return mode === "detail" && jobId !== null
      ? { kind: "job", label, job: jobId, view }
      : { kind: "label", label, view };
  }

  function syncUrl(next: AppRoute, opts?: { replace?: boolean }) {
    if (next.kind !== "preview") {
      rememberRoute(next.label, next);
    }
    navigate(routePath(next), opts);
  }

  function saveWorkspace(labelId: string) {
    if (draft) {
      workspaces.set(labelId, {
        draft,
        otherKindDraft,
        last,
        problem,
        listView,
        userPickedView,
        stageMode,
        selectedId,
      });
    }
    rememberRoute(
      labelId,
      nonPreviewRouteFor(
        labelId,
        stageMode,
        selectedId,
        userPickedView ? listView : null,
      ),
    );
  }

  function releaseWorkspace(ws: LabelWorkspace) {
    releaseAll(ws.draft);
    if (ws.otherKindDraft) {
      releaseAll(ws.otherKindDraft);
    }
  }

  $effect(() => {
    shelf.nav = {
      view: listView,
      counts,
      stageMode,
      canPreview: played.length > 0,
      makingCount: activeMakingCount(jobs, shelf.hold?.making ?? 0),
    };
  });

  export function selectViewFromRail(view: ListView) {
    shelf.shelfCollapsed = false;
    switchListView(view);
  }

  export function openCreateFromRail() {
    if (previewing) {
      leavePreview();
    }
    openCreate();
  }

  // Keep selectedId and URL consistent if a job disappears on another client or after deletion.
  $effect(() => {
    if (jobs !== null && selectedId !== null && selectedJob === null) {
      untrack(() => {
        const gone = selectedId;
        selectedId = null;
        if (stageMode === "detail") {
          stageMode = "create";
        }
        if (router.route.kind === "job" && router.route.job === gone) {
          syncUrl(
            {
              kind: "label",
              label: shelf.current,
              view: currentViewParam(),
            },
            { replace: true },
          );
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

  // Clean up stashed workspaces for labels that no longer exist.
  $effect(() => {
    const labels = shelf.labels;
    if (!labels) {
      return;
    }
    const known = new Set(labels.map((label) => label.id));
    untrack(() => {
      for (const [id, ws] of workspaces) {
        if (!known.has(id)) {
          releaseWorkspace(ws);
          workspaces.delete(id);
        }
      }
    });
  });

  // Release object URLs across all label workspaces when Home unmounts.
  $effect(() => {
    return () => {
      stopSpeechPreview();
      if (draft) {
        releaseAll(draft);
      }
      if (otherKindDraft) {
        releaseAll(otherKindDraft);
      }
      for (const ws of workspaces.values()) {
        releaseWorkspace(ws);
      }
      workspaces.clear();
    };
  });

  // Single route synchronization effect: handles initial load, per-label workspace switching, and popstate navigation.
  $effect(() => {
    const route = router.route;
    untrack(() => {
      if (route.label !== activeLabel) {
        saveWorkspace(activeLabel);
        activeLabel = route.label;

        const saved = workspaces.get(route.label);
        if (saved) {
          draft = saved.draft;
          otherKindDraft = saved.otherKindDraft;
          last = saved.last;
          problem = saved.problem;
          listView = route.view ?? saved.listView;
          userPickedView = route.view !== null ? true : saved.userPickedView;
        } else {
          draft = info ? emptyDraft(info) : null;
          otherKindDraft = null;
          last = null;
          problem = null;
          listView = route.view ?? "storyboard";
          userPickedView = route.view !== null;
        }

        if (route.kind === "job") {
          selectedId = route.job;
          stageMode = "detail";
        } else {
          selectedId = saved?.selectedId ?? null;
          stageMode = "create";
        }

        outdate();
        onStage = null;
        jobs = null;
        videos = [];
        exported = null;
        exportProblem = null;
        orderProblem = null;
        failed = false;
        reordering = false;
        if (route.kind !== "preview") {
          rememberRoute(
            route.label,
            nonPreviewRouteFor(
              route.label,
              stageMode,
              selectedId,
              userPickedView ? listView : null,
            ),
          );
        }
        loadedLabel = route.label;
        void load();
        return;
      }

      if (loadedLabel !== route.label) {
        loadedLabel = route.label;
        if (route.kind !== "preview") {
          rememberRoute(route.label, route);
        }
        void load();
        return;
      }

      if (route.view !== null && route.view !== listView) {
        listView = route.view;
        userPickedView = true;
        if (route.view === "inbox" || route.view === "archive") {
          reordering = false;
        }
      }
      if (route.kind === "job") {
        if (selectedId !== route.job || stageMode !== "detail") {
          selectedId = route.job;
          stageMode = "detail";
          void tick().then(() => {
            if (stageBox) {
              stageBox.scrollTop = 0;
            }
          });
        }
      } else if (route.kind === "label") {
        if (stageMode !== "create") {
          stageMode = "create";
        }
      }
      if (route.kind !== "preview") {
        rememberRoute(route.label, route);
      }
    });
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
      untrack(() => leavePreview(true));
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
    const stashedTouched = [...workspaces.values()].some(
      (ws) =>
        !untouched(ws.draft) ||
        (ws.otherKindDraft !== null && !untouched(ws.otherKindDraft)),
    );
    return (
      (!draft || untouched(draft)) &&
      (!otherKindDraft || untouched(otherKindDraft)) &&
      !stashedTouched &&
      !sending &&
      !previewing &&
      open === null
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
      if (
        !jobs ||
        unfinished(jobs) ||
        exportRunning(exported) ||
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

  function stopSpeechPreview() {
    if (speechAudioEl) {
      speechAudioEl.pause();
      speechAudioEl.currentTime = 0;
      speechAudioEl = null;
    }
    speechPlaying = false;
  }

  function toggleSpeechPreview() {
    const url = draft?.speechAudioUrl;
    if (!url) {
      return;
    }
    if (speechPlaying) {
      stopSpeechPreview();
      return;
    }
    stopSpeechPreview();
    const audio = new Audio(url);
    speechAudioEl = audio;
    speechPlaying = true;
    const done = () => {
      if (speechAudioEl === audio) {
        speechAudioEl = null;
        speechPlaying = false;
      }
    };
    audio.addEventListener("ended", done);
    audio.addEventListener("error", done);
    void audio.play().catch(done);
  }

  function releaseSpeech(form: Draft) {
    if (form.speechObjectUrl) {
      URL.revokeObjectURL(form.speechObjectUrl);
      form.speechObjectUrl = undefined;
    }
  }

  function releaseAll(form: Draft) {
    [form.first, form.last, ...form.refs].forEach(release);
    form.steps.forEach((step) => step.refs.forEach(release));
    releaseSpeech(form);
  }

  function clearSpeech() {
    stopSpeechPreview();
    if (!draft) {
      return;
    }
    releaseSpeech(draft);
    draft.speechFile = null;
    draft.speechRef = undefined;
    draft.speechLabel = undefined;
    draft.speechAudioUrl = undefined;
    draft.speechDurationSecs = undefined;
    draft.speechText = undefined;
    draft.speechCharacter = undefined;
    draft.speechVoiceId = undefined;
    draft.speechStart = "";
  }

  function maybeAutoSecondsForSpeech(durationSecs?: number) {
    if (!draft || !info || typeof draft.seconds !== "number") {
      return;
    }
    if (
      draft.seconds === info.default_seconds ||
      (durationSecs !== undefined && durationSecs > draft.seconds)
    ) {
      draft.seconds = "auto";
    }
  }

  function applySpeechPick(pick: SpeechPick) {
    speechModalOpen = false;
    stopSpeechPreview();
    if (!draft) {
      return;
    }
    releaseSpeech(draft);
    draft.speechFile = null;
    draft.speechRef = pick.ref;
    draft.speechLabel = pick.label;
    draft.speechAudioUrl = pick.audioUrl;
    draft.speechDurationSecs = pick.durationSecs;
    draft.speechText = pick.text;
    draft.speechCharacter = pick.character;
    draft.speechVoiceId = pick.voiceId;
    maybeAutoSecondsForSpeech(pick.durationSecs);
    problem = null;
  }

  function applySpeechFile(file: File) {
    stopSpeechPreview();
    if (!draft) {
      return;
    }
    releaseSpeech(draft);
    const url = URL.createObjectURL(file);
    draft.speechFile = file;
    draft.speechRef = undefined;
    draft.speechLabel = file.name;
    draft.speechAudioUrl = url;
    draft.speechObjectUrl = url;
    draft.speechDurationSecs = undefined;
    draft.speechText = undefined;
    draft.speechCharacter = undefined;
    draft.speechVoiceId = undefined;
    maybeAutoSecondsForSpeech();
    problem = null;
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

  type Got = { file: File } | "gone";

  function held(got: Got): Pick {
    if (got === "gone") {
      return { kind: "gone" };
    }
    const { file } = got;
    const url = URL.createObjectURL(file);
    return { kind: "file", file, url };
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

  function room(target: PickTarget | null): number {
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

  function choose(target: PickTarget) {
    choosing = target;
    chosenFor = target;
    pickerOpen = true;
  }

  function startKeyframeImport() {
    choose("keyframe");
  }

  async function importPickedKeyframe(pick: Pick) {
    const label = shelf.current;
    try {
      const source =
        pick.kind === "file"
          ? { file: pick.file }
          : pick.kind === "asset"
            ? { asset: pick.id }
            : null;
      if (!source) {
        return;
      }
      const created = await importKeyframe(label, source);
      if (created.label === shelf.current) {
        outdate();
        jobs = [...(jobs ?? []), created];
        listView = "storyboard";
        userPickedView = true;
        orderProblem = null;
        await tick();
        document
          .querySelector(`[data-keyframe="${created.id}"]`)
          ?.scrollIntoView({ block: "nearest", behavior: "smooth" });
      }
    } catch (error) {
      orderProblem =
        error instanceof Refused
          ? refusalText(error.error, error.slot, error.message, "still")
          : "キーフレームを追加できませんでした";
    } finally {
      release(pick);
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
    const target = choosing;
    pickerOpen = false;
    choosing = null;
    if (target === "keyframe") {
      if (picks.length > 0) {
        void importPickedKeyframe(picks[0]);
      }
      picks.slice(1).forEach(release);
      return;
    }
    if (target !== null && room(target) > 1) {
      addMany(picks, typeof target === "object" ? (target.row ?? 0) : 0);
    } else if (target !== null && picks.length > 0) {
      put(target, picks[0]);
    }
  }

  /** The reference pictures the window was opened for: their row, how many it holds and takes. */
  function refsOpen(
    target: PickTarget | null,
  ): { row: number; held: number; most: number } | null {
    if (!draft || !info || target === null || typeof target !== "object") {
      return null;
    }
    const row = target.row ?? 0;
    const held = row <= draft.steps.length ? refsOf(draft, row).length : 0;
    return { row, held, most: refsRoom(draft, info, row) };
  }

  /** A character of image-desk was chosen: its pictures go after the reference pictures there, or in their place. */
  function characterChosen(picks: Pick[], replace: boolean, left: number) {
    const open = refsOpen(choosing);
    pickerOpen = false;
    choosing = null;
    if (!draft || !open) {
      picks.forEach(release);
      return;
    }
    const placed = withCharacter(
      refsOf(draft, open.row),
      picks,
      open.most,
      replace,
    );
    if (open.row === 0) {
      draft.refs = placed.refs;
    } else {
      draft.steps[open.row - 1].refs = placed.refs;
    }
    placed.dropped.forEach(release);
    placed.left.forEach(release);
    const out = left + placed.left.length;
    problem = out > 0 ? leftText(out, open.most) : null;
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

  function slotButton(target: PickTarget | null): HTMLElement | null {
    if (target === null || target === "keyframe" || !draft) {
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

  async function putUrls(target: Target, urls: string[], many = false) {
    if (!draft || urls.length === 0) {
      return;
    }
    const toFetch = many ? urls : urls.slice(0, 1);
    const label = shelf.current || undefined;
    orderProblem = null;
    try {
      const picks: Pick[] = [];
      for (const raw of toFetch) {
        const asset = await importAssetUrl(raw, label);
        picks.push({ kind: "asset", id: asset.id, name: asset.name });
      }
      if (picks.length === 0) {
        return;
      }
      await change(target, () => {
        if (many) {
          addMany(picks, typeof target === "object" ? (target.row ?? 0) : 0);
        } else {
          put(target, picks[0]);
        }
      });
    } catch (error) {
      orderProblem =
        error instanceof Refused && error.message
          ? `URL から画像を取り込めませんでした（${error.message}）`
          : "URL から画像を取り込めませんでした";
    }
  }

  function emptyForMode(currentInfo: Info, mode: CreateMode): Draft {
    const base = emptyDraft(currentInfo);
    base.mode = mode;
    base.kind = mode === "keyframe" ? "still" : "video";
    base.quality = defaultQualityFor(mode);
    if (mode === "dance") {
      base.seconds = "auto";
    }
    return base;
  }

  function ensureWorkspace(labelId: string, currentInfo: Info): LabelWorkspace {
    let ws = workspaces.get(labelId);
    if (!ws) {
      ws = {
        draft: emptyDraft(currentInfo),
        otherKindDraft: null,
        last: null,
        problem: null,
        listView: "storyboard",
        userPickedView: false,
        stageMode: "create",
        selectedId: null,
      };
      workspaces.set(labelId, ws);
    }
    return ws;
  }

  function workspaceDraftFor(
    labelId: string,
    currentInfo: Info,
    mode: CreateMode,
  ): Draft {
    const ws = ensureWorkspace(labelId, currentInfo);
    const kind: Kind = mode === "keyframe" ? "still" : "video";
    if (ws.draft.kind !== kind) {
      const prev = ws.draft;
      ws.draft = ws.otherKindDraft ?? emptyForMode(currentInfo, mode);
      ws.otherKindDraft = prev;
      ws.last = null;
    }
    ws.draft.mode = mode;
    ws.draft.kind = kind;
    ws.draft.quality = defaultQualityFor(mode);
    ws.stageMode = "create";
    ws.problem = null;
    rememberRoute(labelId, {
      kind: "label",
      label: labelId,
      view: ws.userPickedView ? ws.listView : null,
    });
    return ws.draft;
  }

  function switchCreateMode(mode: CreateMode) {
    if (!draft || !info) {
      return;
    }
    const next: CreateMode =
      mode === "keyframe" && !stills
        ? "gacha"
        : mode === "dance" && !controlnetOffered
          ? "gacha"
          : mode;
    const nextKind: Kind = next === "keyframe" ? "still" : "video";
    if (draft.kind !== nextKind) {
      stopSpeechPreview();
      const prev = draft;
      const restored = otherKindDraft ?? emptyForMode(info, next);
      otherKindDraft = prev;
      draft = restored;
      last = null;
    }
    draft.mode = next;
    draft.kind = nextKind;
    draft.quality = defaultQualityFor(next);
    if (next === "dance") {
      draft.seconds = "auto";
    } else if (
      draft.raw &&
      draft.seconds === "auto" &&
      !draft.speechFile &&
      !draft.speechRef?.trim()
    ) {
      draft.seconds = info.default_seconds;
    }
    if (next !== "cut") {
      draft.between = null;
    }
    if ((next === "gacha" || next === "dance") && draft.last) {
      put("last", null);
    }
    problem = null;
  }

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

  function openCatalog(
    tab: CatalogTab = "videos",
    role: CatalogVideoRole | "" = "",
  ) {
    catalogTab = tab;
    catalogRole = role;
    if (onopencatalog) {
      onopencatalog();
    } else {
      localCatalogOpen = true;
    }
  }

  function closeCatalog() {
    localCatalogOpen = false;
    onclosecatalog?.();
  }

  function ensureVideoCreateDraft() {
    if (stageMode !== "create") {
      openCreateFromRail();
    }
    if (draft && draft.kind !== "video") {
      draft.kind = "video";
      if (draft.mode === "keyframe") {
        draft.mode = "gacha";
      }
    }
  }

  function applyCatalogRefVideo(video: CatalogVideo) {
    ensureVideoCreateDraft();
    if (!draft) return;
    const maxVideos = info?.max_ref_videos ?? 3;
    const cur = draft.refVideos ?? [];
    if (cur.some((rv) => rv.source === "catalog" && rv.id === video.id)) {
      return;
    }
    if (cur.length >= maxVideos) {
      return;
    }
    draft.refVideos = [
      ...cur,
      {
        source: "catalog",
        id: video.id,
        name: video.name,
        durationMs: video.duration_ms,
        hasAudio: Boolean(video.has_audio),
        useAudio: false,
      },
    ];
  }

  function applyCatalogControlVideo(video: CatalogVideo) {
    ensureVideoCreateDraft();
    if (!draft) return;
    if (info?.controlnet) {
      draft.mode = "dance";
      draft.seconds = "auto";
    }
    draft.controlVideo = null;
    draft.controlVideoUrl = `catalog:${video.id}`;
    if (video.recommended_strength != null) {
      draft.controlStrength = String(video.recommended_strength);
    }
  }

  function applyCatalogAsset(asset: Asset) {
    if (stageMode !== "create") {
      openCreateFromRail();
    }
    if (!draft || !info) return;
    const pick = {
      kind: "asset" as const,
      id: asset.id,
      name: asset.name,
      width: asset.width,
      height: asset.height,
    };
    draft.refs = addRefs(draft.refs, [pick], info.max_refs).refs;
  }

  function removeRefVideo(index: number) {
    if (!draft?.refVideos) return;
    const next = draft.refVideos.filter((_, i) => i !== index);
    draft.refVideos = next.length > 0 ? next : undefined;
  }

  function toggleRefVideoAudio(index: number) {
    if (!draft?.refVideos?.[index]) return;
    draft.refVideos = draft.refVideos.map((rv, i) =>
      i === index ? { ...rv, useAudio: !rv.useAudio } : rv,
    );
  }

  function toggleRefmodFromCatalog(name: string) {
    ensureVideoCreateDraft();
    toggleRefmod(name);
  }

  function toggleRefmod(name: string) {
    if (!draft) {
      return;
    }
    const cur = draft.refmods ?? [];
    if (cur.includes(name)) {
      const next = cur.filter((item) => item !== name);
      draft.refmods = next.length > 0 ? next : undefined;
    } else if (cur.length < 8) {
      draft.refmods = [...cur, name];
    }
  }

  function toggleVideoLora(name: string) {
    if (!draft) {
      return;
    }
    const cur = draft.loras ?? [];
    if (cur.includes(name)) {
      const next = cur.filter((item) => item !== name);
      draft.loras = next.length > 0 ? next : undefined;
    } else {
      draft.loras = [...cur, name];
    }
  }

  function openRefmodLibrary() {
    if (onopenrefmodlibrary) {
      onopenrefmodlibrary();
    } else {
      localRefmodLibraryOpen = true;
    }
  }

  function closeRefmodLibrary() {
    localRefmodLibraryOpen = false;
    oncloserefmodlibrary?.();
  }

  function openCreateRefmod() {
    studioRefmod = "create";
  }

  function openRefmodMenu(event: MouseEvent, name: string) {
    event.preventDefault();
    refmodMenu = { name, x: event.clientX, y: event.clientY };
  }

  function openRefmodMenuFromKey(event: KeyboardEvent, name: string) {
    if (
      event.key === "ContextMenu" ||
      (event.shiftKey && event.key === "F10")
    ) {
      event.preventDefault();
      const rect = (event.currentTarget as HTMLElement).getBoundingClientRect();
      refmodMenu = { name, x: rect.left, y: rect.bottom };
    }
  }

  async function quickCloneRefmod(name: string) {
    const target = suggestRefmodCopyName(name, shelf.refmods);
    try {
      const res = await cloneRefmod(name, target);
      applyRefmods(res);
    } catch (error) {
      problem =
        error instanceof Refused
          ? refusalText(error.error, error.slot, error.message, "video")
          : "RefMod を複製できませんでした";
    }
  }

  function refmodMenuItems(name: string): MenuEntry[] {
    const item = findRefmodItem(name);
    const hasAssets = (item?.assets.length ?? 0) > 0;
    const manageable = item?.can_manage === true;
    return [
      {
        text: "編集・作り込み",
        onselect: () => openInspectRefmod(name),
      },
      {
        text: "複製",
        disabled: !manageable,
        note: manageable ? undefined : "組込みサンプル",
        onselect: () => void quickCloneRefmod(name),
      },
      {
        text: "設定画に展開",
        disabled: !hasAssets,
        note: hasAssets ? undefined : "元画像なし",
        onselect: () => expandRefmodToRefs(name),
      },
      {
        text: "リネーム",
        disabled: !manageable,
        note: manageable ? undefined : "組込みサンプル",
        onselect: () => openRenameRefmod(name),
      },
      { separator: true },
      {
        text: "削除",
        danger: true,
        onselect: () => openDeleteRefmod(name),
      },
    ];
  }

  function openInspectRefmod(name: string) {
    studioRefmod = name;
  }

  function closeStudioRefmod() {
    studioRefmod = null;
  }

  function onRefmodStudioApplied(
    result: RefmodChangeResult,
    mode: "create" | "save" | "rebake" | "copy" | "clone" | "decode",
  ) {
    applyRefmods({
      refmods: result.refmods.includes(result.name)
        ? result.refmods
        : [...result.refmods, result.name].sort(),
      items: result.items,
    });
    if (mode === "create") {
      studioRefmod = result.name;
      if (draft) {
        const cur = draft.refmods ?? [];
        if (!cur.includes(result.name) && cur.length < 8) {
          draft.refmods = [...cur, result.name];
        }
      }
    }
  }

  function expandRefmodToRefs(name: string) {
    if (!draft || !info) {
      return;
    }
    const item = findRefmodItem(name);
    if (!item || item.assets.length === 0) {
      return;
    }
    const existingIds = new Set(
      draft.refs
        .filter(
          (pick): pick is Extract<Pick, { kind: "asset" }> =>
            pick.kind === "asset",
        )
        .map((pick) => pick.id),
    );
    const incoming: Pick[] = item.assets
      .filter((asset) => !existingIds.has(asset.id))
      .map((asset) => ({ kind: "asset", id: asset.id, name: asset.name }));
    const max = refsRoom(draft, info);
    const added = addRefs(draft.refs, incoming, max);
    draft.refs = added.refs;
    if (added.left.length > 0) {
      problem = leftText(added.left.length, max);
    }
    if (studioRefmod === name) {
      studioRefmod = null;
    }
  }

  function openRenameRefmod(name: string) {
    renamingRefmod = name;
    renameTarget = name.split("/").pop() ?? name;
    renameError = null;
  }

  function closeRenameRefmod() {
    if (!renameBusy) {
      renamingRefmod = null;
    }
  }

  async function submitRenameRefmod(event: SubmitEvent) {
    event.preventDefault();
    if (!renamingRefmod || renameBusy) {
      return;
    }
    const trimmed = renameTarget.trim();
    if (!trimmed) {
      renameError = "新しい RefMod 名を入力してください";
      return;
    }
    const previous = renamingRefmod;
    renameBusy = true;
    renameError = null;
    try {
      const updated = await updateRefmod(previous, { new_name: trimmed });
      applyRefmods(updated);
      if (draft?.refmods?.includes(previous)) {
        draft.refmods = draft.refmods.map((n) =>
          n === previous ? updated.name : n,
        );
      }
      renamingRefmod = null;
    } catch (error) {
      renameError =
        error instanceof Refused
          ? refusalText(error.error, error.slot, error.message, "video")
          : "RefMod の名前を変更できませんでした";
    } finally {
      renameBusy = false;
    }
  }

  function openDeleteRefmod(name: string) {
    deletingRefmod = name;
    deleteRefmodError = null;
  }

  function closeDeleteRefmod() {
    if (!deleteRefmodBusy) {
      deletingRefmod = null;
    }
  }

  async function confirmDeleteRefmod() {
    if (!deletingRefmod || deleteRefmodBusy) {
      return;
    }
    const target = deletingRefmod;
    deleteRefmodBusy = true;
    deleteRefmodError = null;
    try {
      const result = await deleteRefmod(target);
      applyRefmods(result);
      if (draft?.refmods?.includes(target)) {
        const next = draft.refmods.filter((n) => n !== target);
        draft.refmods = next.length > 0 ? next : undefined;
      }
      deletingRefmod = null;
    } catch (error) {
      deleteRefmodError =
        error instanceof Refused
          ? refusalText(error.error, error.slot, error.message, "video")
          : "RefMod を削除できませんでした";
    } finally {
      deleteRefmodBusy = false;
    }
  }

  function refmodChipTitle(name: string, item?: RefmodItem): string {
    const base = `RefMod「${name}」を適用する（右クリックで編集・複製・削除）`;
    return item?.description ? `${base}\n${item.description}` : base;
  }

  /** Clears words, seed, bridge link and pictures from the creation workbench while keeping mode/settings. */
  function clearDraft() {
    if (!draft || !info) {
      return;
    }
    stopSpeechPreview();
    releaseAll(draft);
    draft = {
      ...draft,
      setting: "",
      instruction: "",
      raw: false,
      background: undefined,
      refmods: undefined,
      loras: undefined,
      speechFile: null,
      speechRef: undefined,
      speechLabel: undefined,
      speechAudioUrl: undefined,
      speechObjectUrl: undefined,
      speechDurationSecs: undefined,
      speechText: undefined,
      speechCharacter: undefined,
      speechVoiceId: undefined,
      speechStart: "",
      seed: "",
      count: 1,
      between: null,
      first: null,
      last: null,
      refs: [],
      steps: [],
    };
    last = null;
    problem = null;
    void tick().then(() => words?.focus());
  }

  function leavePreview(replace = false) {
    onStage = null;
    exitPreview({ replace });
  }

  function closePreview() {
    leavePreview();
    document.getElementById(`tab-${shelf.current}`)?.focus();
  }

  const shortcutDispatcher = createShortcutDispatcher(SHORTCUTS);

  const shortcutHandlers: Partial<Record<ShortcutAction, () => boolean>> = {
    "delete-selected": () => detailView?.deleteViewed() ?? false,
    "toggle-help": () => {
      if (!ontoggleshortcuts) {
        return false;
      }
      ontoggleshortcuts();
      return true;
    },
  };

  function onWindowKeydown(event: KeyboardEvent) {
    closeOnEscape(event);
    if (event.defaultPrevented) {
      shortcutDispatcher.reset();
      return;
    }

    const dialogs = document.querySelectorAll('[aria-modal="true"]');
    const hasMenu = document.querySelector('[role="menu"], .menu') !== null;
    const otherDialogOpen = shortcutsOpen
      ? dialogs.length > 1
      : dialogs.length > 0;
    const overlayOpen = list?.sorting() === true || hasMenu || otherDialogOpen;

    const scopes = new Set<ShortcutScope>(["global"]);
    if (showingDetail && selectedJob) {
      scopes.add("detail");
    }

    const outcome = shortcutDispatcher.handle(event, {
      scopes,
      overlayOpen,
      helpOpen: shortcutsOpen,
    });

    if (outcome.kind === "matched") {
      const handled = shortcutHandlers[outcome.spec.action]?.() ?? false;
      if (handled) {
        event.preventDefault();
      }
    } else if (outcome.kind === "pending" || outcome.kind === "cancelled") {
      event.preventDefault();
    }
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
    onStage = null;
    stageMode = "create";
    syncUrl({
      kind: "label",
      label: shelf.current,
      view: currentViewParam(),
    });
    await tick();
    if (!stageBox || !words) {
      return;
    }
    const scroller =
      stageBox.querySelector<HTMLElement>(".order-body") ?? stageBox;
    scroller.scrollTop = 0;
    const header = document.querySelector("header")?.getBoundingClientRect();
    const scrollerBox = scroller.getBoundingClientRect();
    const top = Math.max((header?.bottom ?? 0) + 8, scrollerBox.top + 8);
    const bottom = Math.min(window.innerHeight - 8, scrollerBox.bottom - 8);
    const box = () => {
      const timeline = words!.getBoundingClientRect();
      const above = setting?.getBoundingClientRect() ?? timeline;
      const combined = { top: above.top, bottom: timeline.bottom };
      return combined.bottom - combined.top <= bottom - top
        ? combined
        : { top: timeline.top, bottom: timeline.bottom };
    };
    const within = scrollToShow(box(), top, bottom);
    if (within !== 0 && scroller.scrollHeight > scroller.clientHeight) {
      scroller.scrollTop += within;
    }
    const by = scrollToShow(
      box(),
      (header?.bottom ?? 0) + 8,
      window.innerHeight,
    );
    if (by !== 0) {
      window.scrollBy({ top: by, behavior: "smooth" });
    }
  }

  function selectJob(job: Job) {
    onStage = null;
    selectedId = job.id;
    stageMode = "detail";
    syncUrl({
      kind: "job",
      label: shelf.current,
      job: job.id,
      view: currentViewParam(),
    });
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
    if (!found) {
      return;
    }
    if (isArchived(found) && listView !== "archive") {
      listView = "archive";
      userPickedView = true;
      reordering = false;
    } else if (isMilestone(found) && listView !== "storyboard") {
      listView = "storyboard";
      userPickedView = true;
    } else if (
      !isArchived(found) &&
      !isMilestone(found) &&
      (listView === "storyboard" || listView === "archive")
    ) {
      listView = "all";
      userPickedView = true;
    }
    selectJob(found);
  }

  function openCreate() {
    onStage = null;
    stageMode = "create";
    syncUrl({
      kind: "label",
      label: shelf.current,
      view: currentViewParam(),
    });
  }

  function closeDetail() {
    const id = selectedId;
    openCreate();
    void tick().then(() => {
      const row = id
        ? document
            .getElementById(`job-${id}`)
            ?.querySelector<HTMLElement>(":scope > .toggle")
        : null;
      regain(row ?? words ?? null);
    });
  }

  function switchListView(view: ListView) {
    listView = view;
    userPickedView = true;
    if (view === "inbox" || view === "archive") {
      reordering = false;
    }
    if (router.route.kind === "preview") {
      navigate(routePath({ kind: "preview", label: shelf.current, view }), {
        replace: true,
      });
      return;
    }
    syncUrl(nonPreviewRouteFor(shelf.current, stageMode, selectedId, view), {
      replace: true,
    });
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

  /** Drops a captured video frame straight into 作業場 as a raw PNG KF候補 (zero re-encoding, stays on detail). */
  async function createKeyframeFromFrame(
    job: Job,
    file: File,
    meta: { take: number; timeSecs: number; kind: "current" | "last" },
  ): Promise<Job | null> {
    const label = shelf.current;
    const base = (job.instruction || job.setting || "コマ").slice(0, 36);
    const suffix =
      meta.kind === "last" ? "最終コマ" : `${meta.timeSecs.toFixed(1)}秒`;
    try {
      const created = await importKeyframe(
        label,
        { file },
        {
          title: `${base}（${suffix}）`,
          milestone: false,
          source: {
            job_id: job.id,
            take: meta.take,
            time_secs: meta.timeSecs,
          },
        },
      );
      if (created.label === shelf.current) {
        outdate();
        jobs = [...(jobs ?? []), created];
      }
      return created;
    } catch (error) {
      orderProblem =
        error instanceof Refused
          ? refusalText(error.error, error.slot, error.message, "still")
          : "KF候補を作れませんでした。もう一度試してください";
      return null;
    }
  }

  /** 1-tap from still detail: refine this still another pass in KF候補 mode. */
  async function refineStill(job: Job, n: number) {
    if (!draft || !info || !stills) {
      return;
    }
    const targetLabel = job.label;
    const file = await fetchPicture(takeFile(job, n), stillName(job.id, n));
    const pick: Pick = file ? fromFile(file) : { kind: "gone" };
    if (shelf.current === targetLabel) {
      switchCreateMode("keyframe");
      use(job, "first", pick);
      void tick().then(() => words?.focus({ preventScroll: true }));
      return;
    }
    const other = workspaceDraftFor(targetLabel, info, "keyframe");
    other.between = null;
    put("first", pick, other);
    other.shape = job.shape;
  }

  /** 1-tap from still detail or Storyboard KF: start a ラフ動画 from this still. */
  async function startGachaFrom(kf: Job | null, takeN?: number) {
    if (!draft || !info) {
      return;
    }
    if (kf === null) {
      switchCreateMode("gacha");
      void showForm().then(() => words?.focus({ preventScroll: true }));
      return;
    }
    const targetLabel = kf.label;
    const n = takeN ?? kf.using ?? kf.take;
    const file = await fetchPicture(takeFile(kf, n), stillName(kf.id, n));
    const pick: Pick = file ? fromFile(file) : { kind: "gone" };
    if (shelf.current === targetLabel) {
      switchCreateMode("gacha");
      use(kf, "first", pick);
      void tick().then(() => words?.focus({ preventScroll: true }));
      return;
    }
    const other = workspaceDraftFor(targetLabel, info, "gacha");
    other.between = null;
    put("first", pick, other);
    put("last", null, other);
    other.shape = kf.shape;
  }

  /** 1-tap from still detail: set up a 360° frozen-instant camera orbit turnaround video using the configured orbit LoRA. */
  async function startOrbitFrom(kf: Job, takeN?: number) {
    if (!draft || !info) {
      return;
    }
    const orbitLora = info.video_loras?.find((lora) => lora.orbit);
    if (!orbitLora) {
      return;
    }
    const targetLabel = kf.label;
    const n = takeN ?? kf.using ?? kf.take;
    const file = await fetchPicture(takeFile(kf, n), stillName(kf.id, n));
    const firstPick: Pick = file ? fromFile(file) : { kind: "gone" };
    const lastPick: Pick = file ? fromFile(file) : { kind: "gone" };
    const inheritedRefmods = kf.source?.job_id
      ? (
          (jobs ?? []).find((one) => one.id === kf.source?.job_id)?.refmods ??
          []
        ).filter((name) => shelf.refmods.includes(name))
      : [];
    const apply = (target: Draft) => {
      target.between = null;
      put("first", firstPick, target);
      put("last", lastPick, target);
      target.shape = kf.shape;
      target.seconds = orbitSeconds(info.seconds, info.default_seconds);
      target.raw = true;
      target.setting = "";
      target.instruction = ORBIT_360_PROMPT;
      target.loras = [orbitLora.name];
      target.refmods =
        inheritedRefmods.length > 0 ? [...inheritedRefmods] : undefined;
      target.quality = "full";
    };
    if (shelf.current !== targetLabel) {
      const other = workspaceDraftFor(targetLabel, info, "cut");
      apply(other);
      return;
    }
    switchCreateMode("cut");
    apply(draft);
    problem = null;
    await showForm();
    words?.focus({ preventScroll: true });
  }

  /** 1-tap from Storyboard gap `KF i -> KF i+1`: set up a 2step 本動画カット bridging both keyframes. */
  async function bridgeCut(startKf: Job, endKf: Job) {
    if (!draft || !info) {
      return;
    }
    const targetLabel = startKf.label;
    const startN = startKf.using ?? startKf.take;
    const endN = endKf.using ?? endKf.take;
    const [startFile, endFile] = await Promise.all([
      fetchPicture(takeFile(startKf, startN), stillName(startKf.id, startN)),
      fetchPicture(takeFile(endKf, endN), stillName(endKf.id, endN)),
    ]);
    const firstPick: Pick = startFile ? fromFile(startFile) : { kind: "gone" };
    const lastPick: Pick = endFile ? fromFile(endFile) : { kind: "gone" };
    if (shelf.current !== targetLabel) {
      const other = workspaceDraftFor(targetLabel, info, "cut");
      other.between = [startKf.id, endKf.id];
      put("first", firstPick, other);
      put("last", lastPick, other);
      other.shape = startKf.shape;
      return;
    }
    switchCreateMode("cut");
    put("first", firstPick);
    put("last", lastPick);
    draft.between = [startKf.id, endKf.id];
    draft.shape = startKf.shape;
    problem = null;
    await showForm();
    words?.focus({ preventScroll: true });
  }

  interface Press {
    label: string;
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
    const baseOpts =
      ordered.kind === "video"
        ? qualityParams(
            ordered.quality ?? defaultQualityFor(ordered.mode ?? "gacha"),
            ordered.ref_image_size,
          )
        : {};
    const count = ordered.count ?? 1;
    const options: TakeOptions = count > 1 ? { ...baseOpts, count } : baseOpts;
    const press: Press = {
      label,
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
      const sameLabel = press.label === shelf.current;
      const to = sameLabel ? addsTo(last, press.order, jobs) : null;
      const seeded = press.seed === "" || /^\d+$/.test(press.seed);
      const hasOpts =
        press.options.steps !== undefined ||
        press.options.megapixels !== undefined ||
        press.options.ref_image_size !== undefined ||
        (press.options.count !== undefined && press.options.count > 1);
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
      const nextLast: Last = { id: job.id, order: press.order };
      if (job.label === shelf.current) {
        last = nextLast;
      } else {
        const ws = workspaces.get(job.label);
        if (ws) {
          ws.last = nextLast;
        }
      }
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
      const message =
        error instanceof Refused
          ? refusalText(error.error, slot, error.message, press.draft.kind)
          : "送れませんでした。もう一度試してください";
      if (press.label === shelf.current) {
        problem = message;
      } else {
        const ws = workspaces.get(press.label);
        if (ws) {
          ws.problem = message;
        }
      }
    }
  }

  async function showJob(job: Job, known: boolean) {
    if (job.label !== shelf.current) {
      const nextView: ListView =
        isKeyframe(job) || isBridgingCut(job) ? "storyboard" : "all";
      const ws = workspaces.get(job.label);
      if (ws) {
        ws.selectedId = job.id;
        ws.stageMode = "detail";
        ws.listView = nextView;
        ws.userPickedView = true;
      }
      rememberRoute(job.label, {
        kind: "job",
        label: job.label,
        job: job.id,
        view: nextView,
      });
      return;
    }
    outdate();
    const listed = jobs ?? [];
    jobs = known ? replaced(listed, job) : [...listed, job];
    if (isKeyframe(job) || isBridgingCut(job)) {
      listView = "storyboard";
      userPickedView = true;
    } else if (!known || listView === "storyboard" || listView === "archive") {
      listView = "all";
      userPickedView = true;
    }
    // Auto-open the newly ordered (or appended) job's detail stage immediately so collapsed wide mode flows without touching the left column.
    selectJob(job);
    await tick();
    const el =
      document.getElementById(`job-${job.id}`) ??
      document.querySelector(`[data-cut="${job.id}"]`) ??
      document.querySelector(`[data-keyframe="${job.id}"]`);
    el?.scrollIntoView({ block: "nearest", behavior: "smooth" });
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

  function again(job: Job, model: string | null, opts: TakeOptions) {
    return added(addTake(job.id, undefined, model ?? undefined, opts));
  }

  function makeWith(job: Job, models: string[], opts: TakeOptions) {
    return added(
      models.length === 1
        ? addTake(job.id, undefined, models[0], opts)
        : addTakes(job.id, models, opts),
    );
  }

  function refine(job: Job, n: number, opts?: { upscale?: boolean }) {
    if (opts?.upscale) {
      const preset = isRoughVideo(job) ? shelf.roughUpscale : shelf.cutUpscale;
      return added(
        refineTake(
          job.id,
          n,
          preset
            ? { upscale: true, upscale_preset: preset }
            : { upscale: true },
        ),
      );
    }
    return added(refineTake(job.id, n));
  }

  function finish1mp(job: Job, n: number) {
    const preset = shelf.roughUpscale;
    return added(
      refineTake(
        job.id,
        n,
        preset
          ? { upscale_megapixels: 1.0, upscale_preset: preset }
          : { upscale_megapixels: 1.0 },
      ),
    );
  }

  function upscale(job: Job, n: number) {
    if (job.kind === "still") {
      return added(upscaleTake(job.id, n));
    }
    const preset = isRoughVideo(job) ? shelf.roughUpscale : shelf.cutUpscale;
    return added(
      upscaleTake(job.id, n, preset ? { upscale_preset: preset } : undefined),
    );
  }

  function removeBackground(job: Job, n: number) {
    return added(removeBackgroundTake(job.id, n));
  }

  async function toggleArchive(job: Job, archived: boolean) {
    try {
      const fresh = await setArchived(job.id, archived);
      if (fresh.label === shelf.current) {
        outdate();
        jobs = replaced(jobs ?? [], fresh);
        void load();
      }
    } catch (error) {
      if (error instanceof Refused) {
        orderProblem = refusalText(error.error, error.slot, error.message);
      } else {
        outdate();
        await load();
      }
    }
  }

  async function toggleJobMilestone(job: Job, next: boolean, chosen?: number) {
    try {
      const fresh = await setMilestone(job.id, next, chosen);
      if (fresh.label === shelf.current) {
        outdate();
        jobs = replaced(jobs ?? [], fresh);
        // Recompute export video list (Storyboard cuts supersede non-milestone ones)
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
    return file ? { file } : "gone";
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
    targetLabel: string,
    again: Job | null,
  ) {
    if (mine !== editing) {
      releaseAll(next);
      return;
    }
    if (shelf.current === targetLabel) {
      putBack(next, again);
      return;
    }
    next.kind = info ? formKind(next.kind, info) : next.kind;
    if (next.kind === "video" && next.mode === "keyframe") {
      next.mode = "gacha";
    }
    if (!info) {
      releaseAll(next);
      return;
    }
    const ws = ensureWorkspace(targetLabel, info);
    if (ws.draft.kind === next.kind) {
      releaseAll(ws.draft);
      ws.draft = next;
    } else {
      if (ws.otherKindDraft) {
        releaseAll(ws.otherKindDraft);
      }
      ws.otherKindDraft = ws.draft;
      ws.draft = next;
    }
    ws.last =
      again && madeAs(again, next)
        ? { id: again.id, order: sameness(next, targetLabel) }
        : null;
    ws.problem = null;
    ws.stageMode = "create";
    rememberRoute(targetLabel, {
      kind: "label",
      label: targetLabel,
      view: ws.userPickedView ? ws.listView : null,
    });
  }

  /** Copies prompt (`setting`, `instruction`) and reference pictures (`refs`) from `job` without clearing current start/end frames or Storyboard link. */
  async function copyStyleFrom(job: Job) {
    if (!info || !draft) {
      return;
    }
    const targetLabel = job.label;
    const wants = wanted(job);
    const copiedRefs = await Promise.all(wants.refs.map(copyOf));
    const picks = copiedRefs.map(held);
    const apply = (target: Draft) => {
      target.refs.forEach(release);
      target.refs = picks;
      if (target.kind === "video") {
        if (job.kind === "video") {
          target.setting = job.setting ?? "";
          target.refmods =
            job.refmods && job.refmods.length > 0
              ? [...job.refmods]
              : undefined;
          target.loras =
            job.loras && job.loras.length > 0 ? [...job.loras] : undefined;
        }
        target.instruction = job.instruction;
      } else {
        target.instruction = job.instruction || job.setting || "";
        target.steps = [];
      }
    };
    if (shelf.current !== targetLabel) {
      const ws = ensureWorkspace(targetLabel, info);
      apply(ws.draft);
      ws.last = null;
      ws.problem = null;
      ws.stageMode = "create";
      rememberRoute(targetLabel, {
        kind: "label",
        label: targetLabel,
        view: ws.userPickedView ? ws.listView : null,
      });
      return;
    }
    apply(draft);
    last = null;
    problem = null;
    await showForm();
    words?.focus({ preventScroll: true });
  }

  async function directJob(
    job: Job,
    shownTake: Take,
    cues: DirectedCue[],
    opts: { keepSeed: boolean; mode: "submit" | "edit" },
  ) {
    if (!info || !draft || cues.length === 0) {
      return;
    }
    const basePrompts =
      job.clip_prompts && job.clip_prompts.length > 0
        ? [...job.clip_prompts]
        : job.prompt && job.prompt.trim() !== ""
          ? [job.prompt]
          : [];
    if (basePrompts.length === 0) {
      throw new Error("この仕事には元プロンプトがありません");
    }
    const hasLastFrame = job.pictures.last !== null;
    const translated = await Promise.all(
      cues.map(async (cue) => {
        const target = mapTimeToClip(
          cue.timeSecs,
          job.seconds,
          basePrompts.length,
          hasLastFrame,
        );
        const context = buildCueContext(basePrompts[target.clipIndex] ?? "");
        const res = await translateCue(cue.text, context);
        return { timeSecs: cue.timeSecs, englishCue: res.cue };
      }),
    );
    const { prompts: spliced } = applyCuesToJobPrompts(
      basePrompts,
      translated,
      job.seconds,
      hasLastFrame,
    );
    const got = await copiesOf(job);

    if (opts.mode === "edit") {
      const mine = ++editing;
      const targetLabel = job.label;
      const next = draftFrom(job, info, draft.model, draft.imageModel);
      const slot = (one: Got | null) => (one === null ? null : held(one));
      const directSeconds = info.seconds.includes(job.seconds)
        ? job.seconds
        : info.default_seconds;
      fillIn(
        {
          ...next,
          raw: true,
          setting: "",
          instruction:
            spliced.length > 1 ? spliced.join("\n---\n") : (spliced[0] ?? ""),
          seconds: directSeconds,
          seed: opts.keepSeed ? String(shownTake.seed) : "",
          first: slot(got.first),
          last: slot(got.last),
          refs: got.refs.map(held),
          steps: [],
        },
        mine,
        targetLabel,
        null,
      );
      return;
    }

    const firstFile = got.first && got.first !== "gone" ? got.first.file : null;
    const lastFile = got.last && got.last !== "gone" ? got.last.file : null;
    const refFiles = got.refs.flatMap((one) =>
      one !== "gone" ? [one.file] : [],
    );
    const form = directedOrderForm(job, shownTake, cues, spliced, {
      keepSeed: opts.keepSeed,
      label: job.label,
      offeredModels: info.models.map((m) => m.name),
      fallbackModel: info.default_model,
      first: firstFile,
      last: lastFile,
      refs: refFiles,
    });
    try {
      const created = await postOrder(form);
      await showJob(created, false);
    } catch (error) {
      if (error instanceof Refused) {
        throw new Error(
          refusalText(error.error, error.slot, error.message, "video"),
        );
      }
      throw error;
    }
  }

  async function rippleJob(
    job: Job,
    shownTake: Take,
    anchors: RippleAnchorInput[],
    opts: { note?: string },
  ) {
    if (!info || anchors.length === 0) {
      return;
    }
    try {
      const created = await rippleTake(job.id, shownTake.n, anchors, opts);
      await showJob(created, false);
    } catch (error) {
      if (error instanceof Refused) {
        throw new Error(
          refusalText(error.error, error.slot, error.message, "video"),
        );
      }
      throw error;
    }
  }

  async function edit(job: Job) {
    if (!info || !draft) {
      return;
    }
    const mine = ++editing;
    const targetLabel = job.label;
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
      targetLabel,
      job,
    );
  }

  function putBack(next: Draft, again: Job | null) {
    next.kind = info ? formKind(next.kind, info) : next.kind;
    if (next.kind === "video" && next.mode === "keyframe") {
      next.mode = "gacha";
    }
    if (draft) {
      if (draft.kind !== next.kind) {
        // Stash the other kind's draft instead of discarding it (e.g. loading a KF候補 won't wipe video prompts/refs).
        if (otherKindDraft) {
          releaseAll(otherKindDraft);
        }
        otherKindDraft = draft;
      } else {
        releaseAll(draft);
      }
    }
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

  /** Merges a reordered subset (e.g. Storyboard keyframes) back into the full label order. */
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

  function moveKeyframe(id: string, delta: -1 | 1) {
    const kfs = (jobs ?? []).filter(isKeyframe).map((kf) => kf.id);
    const index = kfs.indexOf(id);
    const target = index + delta;
    if (index < 0 || target < 0 || target >= kfs.length) {
      return;
    }
    const next = [...kfs];
    [next[index], next[target]] = [next[target], next[index]];
    arrange(next, id);
  }

  function reorderKeyframe(fromId: string, toId: string) {
    const kfs = (jobs ?? []).filter(isKeyframe).map((kf) => kf.id);
    const next = reorderKeyframeIds(kfs, fromId, toId);
    if (next.some((id, idx) => id !== kfs[idx])) {
      arrange(next, fromId);
    }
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

  const removingJobs = new Set<string>();
  const forgettingTakes = new Set<string>();

  async function remove(job: Job, asked = true) {
    if (removingJobs.has(job.id)) {
      return;
    }
    removingJobs.add(job.id);
    deleting = null;
    const at = (jobs ?? []).findIndex((one) => one.id === job.id);
    const card = document.getElementById(`job-${job.id}`);
    const inDetail = selectedId === job.id && showingDetail;
    const from =
      asked || inDetail || (card?.contains(document.activeElement) ?? false);
    if (selectedId === job.id) {
      selectedId = null;
      stageMode = "create";
      syncUrl(
        { kind: "label", label: shelf.current, view: currentViewParam() },
        { replace: true },
      );
    }
    try {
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
    } finally {
      removingJobs.delete(job.id);
    }
  }

  async function forgetTake(job: Job, n: number) {
    const key = `${job.id}:${n}`;
    if (forgettingTakes.has(key)) {
      return;
    }
    forgettingTakes.add(key);
    const at = (jobs ?? []).findIndex((one) => one.id === job.id);
    try {
      await deleteTake(job.id, n).catch(() => undefined);
      outdate();
      await load();
      await tick();
      regain(inPlaceOf(job.id, at));
    } finally {
      forgettingTakes.delete(key);
    }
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
      syncUrl(
        { kind: "label", label: shelf.current, view: currentViewParam() },
        { replace: true },
      );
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

  function pickerTitle(target: PickTarget | null): string {
    if (target === "keyframe") {
      return "キーフレームにする画像を選ぶ";
    }
    const place = typeof target === "string" ? target : "ref";
    return `${placeName(place, ordering)}を選ぶ`;
  }
</script>

<svelte:window
  onkeydown={onWindowKeydown}
  onblur={() => shortcutDispatcher.reset()}
/>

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
  class:in-detail={showingDetail}
  class:collapsed={shelfCollapsed}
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
        {#snippet stageTabs()}
          {#if selectedJob}
            <div class="stage-seg" role="group" aria-label="作業エリア">
              <button
                class="stage-tab"
                type="button"
                aria-pressed={stageMode === "create"}
                onclick={openCreate}
              >
                作成窓口
              </button>
              <button
                class="stage-tab"
                type="button"
                aria-pressed={stageMode === "detail"}
                onclick={() => selectedJob && selectJob(selectedJob)}
              >
                選別・詳細
              </button>
            </div>
          {/if}
        {/snippet}

        {#if showingDetail && selectedJob}
          {@const sourceJob = selectedJob.source
            ? ((jobs ?? []).find((j) => j.id === selectedJob.source?.job_id) ??
              null)
            : null}
          {@const derivedJobs = derivedJobsOf(jobs ?? [], selectedJob.id)}
          {@const stillCandidates = (jobs ?? []).filter(
            (j) => j.kind === "still" && j.using !== null,
          )}
          <JobDetail
            bind:this={detailView}
            job={selectedJob}
            {info}
            {now}
            fps={info.fps}
            wide={shelfCollapsed}
            {stageTabs}
            {sourceJob}
            {derivedJobs}
            {stillCandidates}
            usual={(made) => usual(jobs ?? [], selectedJob, made)}
            hasPrev={prevJobId !== null}
            hasNext={nextJobId !== null}
            onprev={() => selectJobById(prevJobId)}
            onnext={() => selectJobById(nextJobId)}
            onclose={closeDetail}
            onagain={(model, opts) => void again(selectedJob, model, opts)}
            onwith={(models, opts) => void makeWith(selectedJob, models, opts)}
            onrefine={(n, opts) => void refine(selectedJob, n, opts)}
            onfinish1mp={(n) => void finish1mp(selectedJob, n)}
            onupscale={(n) => void upscale(selectedJob, n)}
            onremoveBackground={(n) => void removeBackground(selectedJob, n)}
            onmilestone={(next, chosen) =>
              void toggleJobMilestone(selectedJob, next, chosen)}
            onarchive={(archived) => void toggleArchive(selectedJob, archived)}
            oncreatekeyframe={(file, meta) =>
              createKeyframeFromFrame(selectedJob, file, meta)}
            onopenjob={(id) => selectJobById(id)}
            onrefineStill={(n) => void refineStill(selectedJob, n)}
            ongachaFromStill={(n) => void startGachaFrom(selectedJob, n)}
            onorbitFromStill={(n) => void startOrbitFrom(selectedJob, n)}
            oncopystyle={() => void copyStyleFrom(selectedJob)}
            ondirect={(take, cues, opts) =>
              directJob(selectedJob, take, cues, opts)}
            onripple={(take, anchors, opts) =>
              rippleJob(selectedJob, take, anchors, opts)}
            onedit={() => void edit(selectedJob)}
            oncancel={() => void cancel(selectedJob)}
            ondelete={() => askDelete(selectedJob)}
            ondiscard={() => void remove(selectedJob, false)}
            onforget={(n) => void forgetTake(selectedJob, n)}
            onsettle={(n) => askSettle(selectedJob, n)}
            onchoose={(n) => useTake(selectedJob, n)}
            onretake={(n) => void makeAgain(selectedJob, n)}
            onmove={() => askWhere(selectedJob)}
          />
        {/if}

        <form class="order" hidden={showingDetail} {onsubmit}>
          {#snippet slotsOf(draft: Draft, info: Info)}
            <div class="slots">
              <Slot
                id={slotId("first", draft.refs.length)}
                label={placeName("first", ordering)}
                hint={still
                  ? "この絵を補正して KF候補を作ります（無ければ言葉から生成）"
                  : "動画の最初のコマになります"}
                pick={draft.first}
                onchoose={() => choose("first")}
                onfiles={(files) => void putFile("first", files)}
                onurls={(urls) => void putUrls("first", urls)}
                onclear={() => void clear("first")}
              />
              {#if createMode === "cut"}
                <Slot
                  id={slotId("last", draft.refs.length)}
                  label={placeName("last", ordering)}
                  hint="動画の最後のコマになります"
                  pick={draft.last}
                  onchoose={() => choose("last")}
                  onfiles={(files) => void putFile("last", files)}
                  onurls={(urls) => void putUrls("last", urls)}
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
                  onurls={(urls) => void putUrls({ ref: n }, urls)}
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
                  onurls={(urls) =>
                    void putUrls({ ref: draft?.refs.length ?? 0 }, urls, true)}
                  onclear={() => undefined}
                  many
                />
              {/if}
            </div>
          {/snippet}

          <div class="create-bar">
            {#if selectedJob}
              {@render stageTabs()}
            {:else}
              <h2 class="create-heading">作成窓口</h2>
            {/if}
            {#if hasDraftInput}
              <button
                class="btn quiet clear-btn"
                type="button"
                onclick={clearDraft}
              >
                下書きをクリア
              </button>
            {/if}
          </div>

          <div class="order-body">
            {#if bridgeLabels}
              <div class="bridge-banner" role="status">
                <Icon name="storyboard" />
                <span
                  >絵コンテ：{bridgeLabels.from} → {bridgeLabels.to} の本動画カット</span
                >
                <button
                  class="icon-btn mini"
                  type="button"
                  aria-label="絵コンテ紐づけを外す"
                  title="絵コンテ紐づけを外す"
                  onclick={() => {
                    if (draft) {
                      draft.between = null;
                    }
                  }}
                >
                  <Icon name="x" />
                </button>
              </div>
            {/if}

            {#if problem}
              <p class="problem" role="alert">{problem}</p>
            {/if}

            <!-- Card 1: Mode & visual materials -->
            <section class="form-card" aria-label="撮影モードと素材">
              <div class="form-card-head">
                <h3 class="form-card-title">撮影モードと素材</h3>
                <fieldset class="kind">
                  <legend>作成モード</legend>
                  <label>
                    <input
                      type="radio"
                      name="create-mode"
                      value="gacha"
                      checked={createMode === "gacha"}
                      onchange={() => switchCreateMode("gacha")}
                    />
                    <span>ラフ動画</span>
                  </label>
                  {#if stills}
                    <label>
                      <input
                        type="radio"
                        name="create-mode"
                        value="keyframe"
                        checked={createMode === "keyframe"}
                        onchange={() => switchCreateMode("keyframe")}
                      />
                      <span>KF候補</span>
                    </label>
                  {/if}
                  <label>
                    <input
                      type="radio"
                      name="create-mode"
                      value="cut"
                      checked={createMode === "cut"}
                      onchange={() => switchCreateMode("cut")}
                    />
                    <span>本動画カット</span>
                  </label>
                  {#if controlnetOffered}
                    <label>
                      <input
                        type="radio"
                        name="create-mode"
                        value="dance"
                        checked={createMode === "dance"}
                        onchange={() => switchCreateMode("dance")}
                      />
                      <span>ダンス</span>
                    </label>
                  {/if}
                </fieldset>
              </div>

              {@render slotsOf(draft, info)}

              {#if danceMode}
                <div class="dance-media">
                  {#if shelf.refmodsAvailable || shelf.refmods.length > 0}
                    <fieldset class="refmods">
                      <legend>RefMod</legend>
                      {#each shelf.refmods as name (name)}
                        {@const item = findRefmodItem(name)}
                        <!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
                        <label
                          title={refmodChipTitle(name, item)}
                          oncontextmenu={(event) => openRefmodMenu(event, name)}
                        >
                          <input
                            type="checkbox"
                            checked={draft.refmods?.includes(name) ?? false}
                            onchange={() => toggleRefmod(name)}
                            onkeydown={(event) =>
                              openRefmodMenuFromKey(event, name)}
                          />
                          <span>{name}</span>
                        </label>
                      {/each}
                    </fieldset>
                  {/if}
                  <div class="media-row">
                    <span class="media-label">お手本</span>
                    {#if draft.controlVideo}
                      <span class="media-chip" title={draft.controlVideo.name}>
                        <span class="media-name">{draft.controlVideo.name}</span
                        >
                        <button
                          class="icon-btn mini"
                          type="button"
                          aria-label="お手本動画を外す"
                          onclick={() => {
                            if (draft) {
                              draft.controlVideo = null;
                            }
                          }}
                        >
                          <Icon name="x" />
                        </button>
                      </span>
                    {:else}
                      <input
                        class="media-input"
                        type="text"
                        aria-label="お手本動画 URL"
                        placeholder="お手本動画 URL（depot 等）またはファイルを選択"
                        bind:value={draft.controlVideoUrl}
                      />
                    {/if}
                    <button
                      class="btn media-pick"
                      type="button"
                      onclick={() => openCatalog("videos", "depth")}
                    >
                      カタログ
                    </button>
                    <button
                      class="btn media-pick"
                      type="button"
                      onclick={() => controlFileInput?.click()}
                    >
                      動画を選ぶ
                    </button>
                  </div>
                  <div class="media-row">
                    <span class="media-label">BGM</span>
                    {#if draft.bgmFile}
                      <span class="media-chip" title={draft.bgmFile.name}>
                        <span class="media-name">{draft.bgmFile.name}</span>
                        <button
                          class="icon-btn mini"
                          type="button"
                          aria-label="BGM を外す"
                          onclick={() => {
                            if (draft) {
                              draft.bgmFile = null;
                            }
                          }}
                        >
                          <Icon name="x" />
                        </button>
                      </span>
                    {:else}
                      <input
                        class="media-input"
                        type="text"
                        aria-label="BGM URL"
                        placeholder="YouTube / 音声 URL（任意）"
                        bind:value={draft.bgmUrl}
                      />
                    {/if}
                    <input
                      class="media-offset"
                      type="text"
                      inputmode="decimal"
                      aria-label="BGM 開始秒"
                      title="BGM の開始位置（秒・無音カット用）"
                      placeholder="開始秒"
                      bind:value={draft.bgmStart}
                    />
                    <button
                      class="btn media-pick"
                      type="button"
                      onclick={() => bgmFileInput?.click()}
                    >
                      音声を選ぶ
                    </button>
                  </div>
                </div>
              {/if}
            </section>

            <!-- Card 2: Shooting directions & dialogue -->
            <section class="form-card" aria-label="撮影指示">
              <div class="form-card-head">
                <h3 class="form-card-title">撮影指示</h3>
                <span class="form-card-note"
                  >日本語で入力・Ctrl+Enter で撮影</span
                >
              </div>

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
                  onurls={(row, urls) =>
                    void putUrls({ ref: 0, row }, urls, true)}
                  onclear={(row, n) => put({ ref: n, row }, null)}
                  {onkeydown}
                />
              {:else}
                {#if !draft.raw}
                  <label class="field-group">
                    <span class="field-label">
                      設定
                      <span class="field-sub">（場所・見た目・カメラ）</span>
                    </span>
                    <textarea
                      bind:this={setting}
                      bind:value={draft.setting}
                      rows="2"
                      aria-label="設定"
                      placeholder="場所・見た目・カメラなど（省略可）"
                      {onkeydown}></textarea>
                  </label>
                {/if}
                <label class="field-group">
                  <span class="field-label">
                    {draft.raw ? "英語プロンプト" : "タイムライン"}
                    {#if !draft.raw}
                      <span class="field-sub">（動き・セリフ）</span>
                    {/if}
                  </span>
                  <textarea
                    bind:this={words}
                    bind:value={draft.instruction}
                    rows={draft.raw ? 5 : 3}
                    aria-label="タイムライン"
                    placeholder={draft.raw
                      ? "英語プロンプトをそのまま入力（クリップ別に分けるときは --- の行で区切る）"
                      : "起きる事を順に書く（動き・セリフ。日本語で書けます）"}
                    {onkeydown}></textarea>
                </label>
                {#if hasSpeech}
                  <div class="speech-bar" role="region" aria-label="セリフ音声">
                    {#if draft.speechAudioUrl}
                      <button
                        class="icon-btn mini"
                        type="button"
                        aria-label={speechPlaying
                          ? "セリフ音声を停止"
                          : "セリフ音声を試聴"}
                        title={speechPlaying ? "停止" : "試聴"}
                        onclick={toggleSpeechPreview}
                      >
                        <Icon name={speechPlaying ? "square" : "play"} />
                      </button>
                    {/if}
                    <span class="speech-icon" aria-hidden="true">
                      <Icon name="mic" />
                    </span>
                    <span class="speech-summary" title={speechSummary}>
                      {speechSummary}
                    </span>
                    <input
                      class="media-offset"
                      type="text"
                      inputmode="decimal"
                      aria-label="セリフ開始秒"
                      title="音声の開始位置（秒・空欄で 0 秒）"
                      placeholder="開始秒"
                      bind:value={draft.speechStart}
                    />
                    {#if voiceStudioOffered}
                      <button
                        class="btn media-pick"
                        type="button"
                        onclick={() => (speechModalOpen = true)}
                      >
                        変更
                      </button>
                    {/if}
                    <button
                      class="icon-btn mini"
                      type="button"
                      aria-label="セリフ音声を外す"
                      title="セリフ音声を外す"
                      onclick={clearSpeech}
                    >
                      <Icon name="x" />
                    </button>
                  </div>
                {/if}
                {#if (draft.refVideos?.length ?? 0) > 0}
                  <div class="ref-videos-strip" aria-label="参照動画">
                    {#each draft.refVideos ?? [] as rv, idx (`${rv.source}-${rv.name}-${idx}`)}
                      <div class="ref-video-chip">
                        <span class="ref-video-tag"
                          >&lt;Video {idx + 1}&gt;</span
                        >
                        <span class="media-name" title={rv.name}>{rv.name}</span
                        >
                        {#if rv.source !== "file" && rv.source !== "url" && rv.durationMs}
                          <span class="ref-video-meta num"
                            >{formatDurationMs(rv.durationMs)}</span
                          >
                        {/if}
                        {#if rv.source === "file" || rv.source === "url" || rv.hasAudio}
                          <label
                            class="ref-video-audio"
                            title="この参照動画の音声も <Audio> として渡す"
                          >
                            <input
                              type="checkbox"
                              checked={rv.useAudio}
                              onchange={() => toggleRefVideoAudio(idx)}
                            />
                            <span>音声</span>
                          </label>
                        {/if}
                        <button
                          class="icon-btn mini"
                          type="button"
                          aria-label={`参照動画 ${idx + 1} を外す`}
                          onclick={() => removeRefVideo(idx)}
                        >
                          <Icon name="x" />
                        </button>
                      </div>
                    {/each}
                  </div>
                {/if}
              {/if}
            </section>

            <!-- Card 3: Generation conditions & advanced details -->
            <section class="form-card" aria-label="生成条件">
              <div class="form-card-head">
                <h3 class="form-card-title">生成条件</h3>
                <span class="form-card-note">{defaultConditionNote}</span>
              </div>

              <div class="options">
                {#if !still}
                  <fieldset>
                    <legend>長さ</legend>
                    <label
                      title={danceMode
                        ? "お手本動画の長さに合わせて自動連結します"
                        : hasSpeech
                          ? "セリフ音声の長さに合わせて最適な長さを自動で選びます"
                          : draft.raw
                            ? "プロンプトをそのまま送る場合は長さを明示してください"
                            : "AI がプロンプト作成時に動きに合う最適な長さを自動で選びます"}
                    >
                      <input
                        type="radio"
                        name="seconds"
                        value="auto"
                        disabled={Boolean(draft.raw) &&
                          !danceMode &&
                          !hasSpeech}
                        bind:group={draft.seconds}
                      />
                      <span>おまかせ</span>
                    </label>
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
                <fieldset class="rounds">
                  <legend>回数</legend>
                  {#each ROUNDS_OPTIONS as n (n)}
                    <label>
                      <input
                        type="radio"
                        name="rounds"
                        value={n}
                        checked={(draft.count ?? 1) === n}
                        onchange={() => {
                          if (draft) {
                            draft.count = n;
                          }
                        }}
                      />
                      <span>{n} {still ? "枚" : "回"}</span>
                    </label>
                  {/each}
                </fieldset>
              </div>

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

              <details class="more">
                <summary>
                  {#if still}
                    {draft.background && draft.background !== "scene"
                      ? `詳しい設定（${backgroundLabel(draft.background)}）`
                      : "詳しい設定"}
                  {:else}
                    {@const parts = [
                      `品質：${qualityLabel(activeQuality, draft.ref_image_size)}`,
                      ...(draft.background && draft.background !== "scene"
                        ? [backgroundLabel(draft.background)]
                        : []),
                      ...((draft.refmods?.length ?? 0) > 0
                        ? [`RefMod ${draft.refmods!.length}`]
                        : []),
                      ...((draft.loras?.length ?? 0) > 0
                        ? [`LoRA ${draft.loras!.length}`]
                        : []),
                      ...((draft.refVideos?.length ?? 0) > 0
                        ? [`参照動画 ${draft.refVideos!.length}`]
                        : []),
                      ...(hasSpeech ? [formatSpeechBadge(draft)] : []),
                    ]}
                    {`詳しい設定（${parts.join("・")}）`}
                  {/if}
                </summary>
                <div class="more-body">
                  <fieldset class="bg-mode">
                    <legend>背景</legend>
                    {#each BACKGROUND_OPTIONS as option (option.value)}
                      <label title={option.hint}>
                        <input
                          type="radio"
                          name="background"
                          value={option.value}
                          checked={(draft.background ?? "scene") ===
                            option.value}
                          onchange={() => {
                            if (draft) {
                              draft.background =
                                option.value === "scene"
                                  ? undefined
                                  : option.value;
                            }
                          }}
                        />
                        <span>{option.label}</span>
                      </label>
                    {/each}
                  </fieldset>
                  {#if !still}
                    <fieldset class="ref-image-size">
                      <legend>設定画サイズ</legend>
                      {#each REF_IMAGE_SIZE_OPTIONS as option (option.value)}
                        <label title={option.hint}>
                          <input
                            type="radio"
                            name="ref-image-size"
                            value={option.value}
                            checked={(draft.ref_image_size ?? "match") ===
                              option.value}
                            onchange={() => {
                              if (draft) {
                                draft.ref_image_size =
                                  option.value === "match"
                                    ? undefined
                                    : option.value;
                              }
                            }}
                          />
                          <span>{option.label}</span>
                        </label>
                      {/each}
                    </fieldset>
                    <fieldset class="quality-steps">
                      <legend>ステップ</legend>
                      {#each STEPS_OPTIONS as option (option.value)}
                        <label title={option.hint}>
                          <input
                            type="radio"
                            name="quality-steps"
                            value={option.value}
                            checked={activeQuality === option.value}
                            onchange={() => {
                              if (draft) {
                                draft.quality = option.value;
                              }
                            }}
                          />
                          <span>{option.label}</span>
                        </label>
                      {/each}
                    </fieldset>
                    {#if !danceMode && (shelf.refmodsAvailable || shelf.refmods.length > 0)}
                      <fieldset class="refmods">
                        <legend>RefMod</legend>
                        {#each shelf.refmods as name (name)}
                          {@const item = findRefmodItem(name)}
                          <!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
                          <label
                            title={refmodChipTitle(name, item)}
                            oncontextmenu={(event) =>
                              openRefmodMenu(event, name)}
                          >
                            <input
                              type="checkbox"
                              checked={draft.refmods?.includes(name) ?? false}
                              onchange={() => toggleRefmod(name)}
                              onkeydown={(event) =>
                                openRefmodMenuFromKey(event, name)}
                            />
                            <span>{name}</span>
                          </label>
                        {/each}
                        {#if shelf.refmodsAvailable}
                          <button
                            class="all-models"
                            type="button"
                            title="RefMod スタジオを開いて新しい RefMod を作成する"
                            onclick={openCreateRefmod}
                          >
                            + 新規作成
                          </button>
                          <button
                            class="all-models"
                            type="button"
                            title="RefMod 一覧・複製・編集を開く"
                            onclick={openRefmodLibrary}
                          >
                            管理
                          </button>
                        {/if}
                      </fieldset>
                    {/if}
                    {#if (info.video_loras?.length ?? 0) > 0}
                      <fieldset class="video-loras">
                        <legend>LoRA</legend>
                        {#each info.video_loras ?? [] as lora (lora.name)}
                          <label title={`動画 LoRA「${lora.name}」を適用する`}>
                            <input
                              type="checkbox"
                              checked={draft.loras?.includes(lora.name) ??
                                false}
                              onchange={() => toggleVideoLora(lora.name)}
                            />
                            <span>{lora.name}</span>
                          </label>
                        {/each}
                      </fieldset>
                    {/if}
                    <fieldset class="ref-videos-controls">
                      <legend
                        >参照動画（&lt;Video 1&gt;〜&lt;Video {info.max_ref_videos ??
                          3}&gt;）</legend
                      >
                      <button
                        class="all-models"
                        type="button"
                        disabled={(draft.refVideos?.length ?? 0) >=
                          (info.max_ref_videos ?? 3)}
                        onclick={() => openCatalog("videos", "reference")}
                      >
                        カタログから選ぶ
                      </button>
                      <button
                        class="all-models"
                        type="button"
                        disabled={!info.ffmpeg ||
                          (draft.refVideos?.length ?? 0) >=
                            (info.max_ref_videos ?? 3)}
                        onclick={() => refVideoFileInput?.click()}
                      >
                        動画ファイルを追加
                      </button>
                    </fieldset>
                    <fieldset class="speech-controls">
                      <legend>セリフ音声</legend>
                      {#if voiceStudioOffered}
                        <button
                          class="all-models"
                          type="button"
                          title="声工房（irodori-server）でセリフ音声を作成・選択する"
                          onclick={() => (speechModalOpen = true)}
                        >
                          声工房から選ぶ
                        </button>
                      {/if}
                      <button
                        class="all-models"
                        type="button"
                        title="手元の音声ファイル（WAV 等）をリップシンク用に指定する"
                        onclick={() => speechFileInput?.click()}
                      >
                        音声ファイルを選ぶ
                      </button>
                      {#if hasSpeech}
                        <button
                          class="all-models"
                          type="button"
                          onclick={clearSpeech}
                        >
                          外す
                        </button>
                      {/if}
                    </fieldset>
                  {/if}
                  {#if danceMode}
                    <label class="seed">
                      ControlNet 強度
                      <input
                        type="text"
                        inputmode="decimal"
                        placeholder={String(
                          info.default_control_strength ?? 1.2,
                        )}
                        bind:value={draft.controlStrength}
                      />
                    </label>
                  {/if}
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
                  {#if !still}
                    <label class="direct">
                      <input
                        type="checkbox"
                        checked={Boolean(draft.raw)}
                        onchange={(event) => {
                          if (draft) {
                            draft.raw = event.currentTarget.checked;
                            if (
                              draft.raw &&
                              !danceMode &&
                              !hasSpeech &&
                              draft.seconds === "auto" &&
                              info
                            ) {
                              draft.seconds = info.default_seconds;
                            }
                          }
                        }}
                      />
                      <span
                        >LLM を使わずプロンプトをそのまま送る（---
                        行でクリップ分割）</span
                      >
                    </label>
                  {/if}
                </div>
              </details>
            </section>
          </div>

          <div class="order-footer">
            <span class="order-summary">{footerSummary}</span>
            <button class="btn primary submit-btn" type="submit">
              {submitLabel(checkedModels.length, createMode, draft.count ?? 1)}
            </button>
          </div>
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
    <input
      class="file"
      type="file"
      accept="video/*"
      aria-label="お手本動画ファイル"
      tabindex="-1"
      bind:this={controlFileInput}
      onchange={() => {
        const picked = controlFileInput?.files?.[0] ?? null;
        if (draft && picked) {
          draft.controlVideo = picked;
          draft.controlVideoUrl = "";
        }
        if (controlFileInput) {
          controlFileInput.value = "";
        }
      }}
    />
    <input
      class="file"
      type="file"
      accept="video/*"
      aria-label="参照動画ファイル"
      tabindex="-1"
      bind:this={refVideoFileInput}
      onchange={() => {
        const picked = refVideoFileInput?.files?.[0] ?? null;
        const maxVideos = info?.max_ref_videos ?? 3;
        if (draft && picked && (draft.refVideos?.length ?? 0) < maxVideos) {
          draft.refVideos = [
            ...(draft.refVideos ?? []),
            {
              source: "file",
              file: picked,
              name: picked.name,
              useAudio: false,
            },
          ];
        }
        if (refVideoFileInput) {
          refVideoFileInput.value = "";
        }
      }}
    />
    <input
      class="file"
      type="file"
      accept="audio/*,video/*"
      aria-label="BGM 音声ファイル"
      tabindex="-1"
      bind:this={bgmFileInput}
      onchange={() => {
        const picked = bgmFileInput?.files?.[0] ?? null;
        if (draft && picked) {
          draft.bgmFile = picked;
          draft.bgmUrl = "";
        }
        if (bgmFileInput) {
          bgmFileInput.value = "";
        }
      }}
    />
    <input
      class="file"
      type="file"
      accept="audio/*,.wav,.mp3,.flac,.ogg,.m4a"
      aria-label="セリフ音声ファイル"
      tabindex="-1"
      bind:this={speechFileInput}
      onchange={() => {
        const picked = speechFileInput?.files?.[0] ?? null;
        if (picked) {
          applySpeechFile(picked);
        }
        if (speechFileInput) {
          speechFileInput.value = "";
        }
      }}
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

        <div class="shelf-bar">
          <div class="shelf-head-title">
            <span class="shelf-title">{viewTitle}</span>
            <span class="shelf-count">{viewCountSummary}</span>
          </div>
          <div class="shelf-tools">
            {#if listView === "storyboard" && (board.keyframeCount > 0 || board.standaloneCuts.length > 0)}
              <button
                class="btn shelf-add-kf"
                type="button"
                onclick={startKeyframeImport}
              >
                <Icon name="image-plus" />
                <span>KF を追加</span>
              </button>
            {/if}
            {#if canReorder || reordering}
              <button
                class="icon-btn reorder-btn"
                type="button"
                aria-label="並び替え"
                title={reordering ? "並び替えを終わる" : "順番を並び替える"}
                aria-pressed={reordering}
                onclick={() => (reordering = !reordering)}
              >
                <Icon name="arrow-up-down" />
              </button>
            {/if}
          </div>
        </div>

        {#if exportShown}
          {@const { line, reason } = exportShown}
          <div class="export" role="group" aria-label="動画の書き出し">
            <p class="export-line" class:danger={line.tone === "danger"}>
              {#if line.tone === "busy"}
                <span class="spinner" aria-hidden="true"></span>
              {:else if line.tone === "danger"}
                <Icon name="alert-triangle" />
              {/if}
              <span role="status">{line.text}</span>
              {#if line.tone === "done" && exported?.download}
                <a
                  href={exported.download}
                  download={exported.filename ?? "video-desk.mp4"}
                >
                  MP4 をダウンロード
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

        {#if listView === "storyboard"}
          <Storyboard
            {jobs}
            {info}
            {videos}
            {now}
            {reordering}
            selectedId={showingDetail ? selectedId : null}
            playing={previewing ? onStage : null}
            {previewing}
            onselect={selectJob}
            onimport={startKeyframeImport}
            ongacha={(kf) => void startGachaFrom(kf)}
            onbridge={(startKf, endKf) => void bridgeCut(startKf, endKf)}
            onplay={() => askPreview(shelf.current)}
            onplayfrom={(cutId) => {
              if (!previewing) {
                askPreview(shelf.current);
              }
              void tick().then(() => player?.from(cutId));
            }}
            onmovekf={moveKeyframe}
            onreorderkf={reorderKeyframe}
            onrefineStill={(kf, n) => void refineStill(kf, n)}
            onrefine={(cut, n, opts) => void refine(cut, n, opts)}
            onupscale={(cut, n) => void upscale(cut, n)}
            oncopystyle={(job) => void copyStyleFrom(job)}
            onedit={(job) => void edit(job)}
            onmilestone={(job, next) => void toggleJobMilestone(job, next)}
            onarchive={(job, archived) => void toggleArchive(job, archived)}
            onmove={askWhere}
            ondelete={askDelete}
          />
        {:else if visibleJobs.length > 0}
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
            oncopystyle={(job) => void copyStyleFrom(job)}
            onedit={(job) => void edit(job)}
            onarchive={(job, archived) => void toggleArchive(job, archived)}
            onmove={askWhere}
            ondelete={askDelete}
          />
        {:else}
          <p class="empty-filter">
            {listView === "inbox"
              ? "選別待ちはありません"
              : listView === "archive"
                ? "保管庫は空です（残したい仕事は右クリックや ⋯ から送れます）"
                : "作業中の仕事はありません"}
          </p>
        {/if}
      {/if}
    </div>
  {/if}
</div>

{#if pickerOpen}
  {@const open = refsOpen(choosing)}
  <Picker
    title={pickerTitle(choosing)}
    room={room(choosing)}
    stocks={choosing !== null && typeof choosing !== "string"}
    labels={shelf.labels ?? []}
    current={shelf.current}
    imageDesk={info?.image_desk ?? false}
    refsHeld={open?.held ?? 0}
    refsMost={open?.most ?? 1}
    instead={() => slotButton(chosenFor)}
    onfiles={filesInstead}
    onpaste={pastedInto}
    onpick={chosen}
    oncharacter={open ? characterChosen : undefined}
    onclose={() => {
      pickerOpen = false;
      choosing = null;
    }}
  />
{/if}

{#if deleting}
  {@const job = deleting}
  {@const linkedCount = isKeyframe(job)
    ? linkedCutsOf(jobs ?? [], job.id).length
    : 0}
  {@const asked = forgetting(job, linkedCount)}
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
        </button>
      {/each}
    </div>
    {#if moveProblem}
      <p class="problem move-problem" role="alert">{moveProblem}</p>
    {/if}
  </Modal>
{/if}

{#if showingCatalog}
  <CatalogModal
    initialTab={catalogTab}
    initialRole={catalogRole}
    controlnet={info?.controlnet ?? false}
    ffmpeg={info?.ffmpeg ?? true}
    selectedModels={draft ? draftModels(draft) : []}
    activeRefmods={draft?.refmods ?? []}
    refmods={shelf.refmodItems}
    refmodsAvailable={shelf.refmodsAvailable}
    onpickrefvideo={applyCatalogRefVideo}
    onpickcontrolvideo={applyCatalogControlVideo}
    onpickasset={applyCatalogAsset}
    ontogglerefmod={toggleRefmodFromCatalog}
    oncreaterefmod={() => {
      closeCatalog();
      openCreateRefmod();
    }}
    oneditrefmod={openInspectRefmod}
    onrefmodupdated={(res) => applyRefmods(res)}
    onclose={closeCatalog}
  />
{/if}

{#if showingRefmodLibrary}
  <RefmodLibraryModal
    items={shelf.refmodItems}
    allNames={shelf.refmods}
    oncreate={openCreateRefmod}
    onedit={openInspectRefmod}
    ondelete={openDeleteRefmod}
    onapplied={(res) => applyRefmods(res)}
    onclose={closeRefmodLibrary}
  />
{/if}

{#if speechModalOpen && draft}
  <SpeechModal
    initialText={draft.speechText ?? extractDialogueHint(draft.instruction)}
    initialVoiceId={draft.speechVoiceId}
    onpick={applySpeechPick}
    onclose={() => (speechModalOpen = false)}
  />
{/if}

{#if refmodMenu}
  <Menu
    label={`RefMod「${refmodMenu.name}」の操作`}
    x={refmodMenu.x}
    y={refmodMenu.y}
    items={refmodMenuItems(refmodMenu.name)}
    onclose={() => (refmodMenu = null)}
  />
{/if}

{#if studioRefmod !== null}
  {@const studioItem =
    studioRefmod === "create"
      ? null
      : (findRefmodItem(studioRefmod) ?? {
          name: studioRefmod,
          dir: studioRefmod.includes("/")
            ? studioRefmod.slice(0, studioRefmod.lastIndexOf("/"))
            : "",
          kind: "",
          tokens: 0,
          members: 0,
          resolution: 0,
          description: "",
          assets: [],
          can_manage: false,
          can_overwrite: false,
          can_decode: true,
          updated_unix: 0,
        })}
  <RefmodStudioModal
    item={studioItem}
    allNames={shelf.refmods}
    imageDesk={info?.image_desk ?? false}
    labels={shelf.labels ?? []}
    currentLabel={shelf.current}
    formRefs={draft?.refs ?? []}
    onapplied={onRefmodStudioApplied}
    onexpand={expandRefmodToRefs}
    onclose={closeStudioRefmod}
  />
{/if}

{#if renamingRefmod}
  {@const prefix = renamingRefmod.includes("/")
    ? `${renamingRefmod.slice(0, renamingRefmod.lastIndexOf("/") + 1)}`
    : ""}
  <Modal title="RefMod の名前を変更" onclose={closeRenameRefmod}>
    <form class="refmod-form" onsubmit={submitRenameRefmod}>
      <p class="confirm">
        「{renamingRefmod}」のファイル名を変更します。
      </p>
      <label class="refmod-field">
        <span
          >新しい名前（{prefix
            ? `${prefix} 配下・`
            : ""}半角英数字・_・-）</span
        >
        <input
          type="text"
          bind:value={renameTarget}
          maxlength="64"
          pattern="[A-Za-z0-9_-]+"
          required
          disabled={renameBusy}
          data-autofocus
        />
      </label>
      {#if renameError}
        <p class="problem" role="alert">{renameError}</p>
      {/if}
      <div class="actions">
        <button
          class="btn"
          type="button"
          disabled={renameBusy}
          onclick={closeRenameRefmod}
        >
          やめる
        </button>
        <button class="btn primary" type="submit" disabled={renameBusy}>
          {renameBusy ? "変更中…" : "変更"}
        </button>
      </div>
    </form>
  </Modal>
{/if}

{#if deletingRefmod}
  {@const item = findRefmodItem(deletingRefmod)}
  <Modal title="RefMod を削除" onclose={closeDeleteRefmod}>
    <p class="confirm">
      {#if item?.can_manage}
        「{deletingRefmod}」の .safetensors
        ファイルと記録を削除します。この操作は取り消せません。
      {:else}
        「{deletingRefmod}」を一覧から非表示にします。
      {/if}
    </p>
    {#if deleteRefmodError}
      <p class="problem" role="alert">{deleteRefmodError}</p>
    {/if}
    <div class="actions">
      <button
        class="btn"
        type="button"
        disabled={deleteRefmodBusy}
        onclick={closeDeleteRefmod}
      >
        やめる
      </button>
      <button
        class="btn danger"
        type="button"
        disabled={deleteRefmodBusy}
        onclick={confirmDeleteRefmod}
      >
        {deleteRefmodBusy
          ? "削除中…"
          : item?.can_manage
            ? "削除"
            : "非表示にする"}
      </button>
    </div>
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

  .desk
    display: grid
    grid-template-columns: clamp(336px, 32vw, 432px) minmax(0, 1fr)
    align-items: stretch
    gap: 0
    max-width: none
    min-height: calc(100dvh - var(--header-h))
    padding: 0

    @media (max-width: 799px)
      grid-template-columns: minmax(0, 1fr) minmax(0, 1fr)

    > :global(.state), > :global(.state-wrap)
      grid-column: 1 / -1

    &.collapsed
      display: flex
      flex-direction: column
      align-items: stretch
      flex: 1 1 0
      min-height: 0
      width: 100%
      height: 100%
      padding: 0
      overflow: hidden

      .shelf
        display: none

      .stage
        position: static
        top: auto
        flex: 1 1 0
        width: 100%
        height: 100%
        min-height: 0
        max-height: none
        padding: var(--sp-2) var(--sp-4) var(--sp-3)
        overflow: hidden

        > :global(.detail)
          flex: 1 1 0
          min-height: 0

        .order
          flex: 1 1 0
          min-height: 0

        .screen
          flex: 1 1 0
          min-height: 0
          overflow-y: auto
          --room: max(160px, calc(100dvh - var(--header-h) - 180px))

  .shelf
    display: flex
    flex-direction: column
    gap: var(--sp-3)
    grid-column: 1
    grid-row: 1
    min-width: 0
    padding: 0 var(--sp-3) var(--sp-4)
    border-right: 1px solid var(--c-border)
    background: var(--c-surface)

  .stage
    display: flex
    flex-direction: column
    gap: var(--sp-3)
    grid-column: 2
    grid-row: 1
    position: sticky
    top: var(--header-h)
    height: calc(100dvh - var(--header-h))
    min-width: 0
    padding: var(--sp-2) var(--sp-4) var(--sp-3)
    overflow-y: auto
    overscroll-behavior: contain

    > *
      flex-shrink: 0

    &:has(.order:not([hidden]))
      padding-bottom: 0
      overflow: hidden

  .stage-seg
    display: inline-flex
    align-items: center
    gap: 2px
    padding: 2px
    border: 1px solid var(--c-border)
    border-radius: var(--radius-sm)
    background: var(--c-wash-base)

  .stage-tab
    height: 26px
    padding: 0 11px
    border: 1px solid transparent
    border-radius: 4px
    background: transparent
    color: var(--c-muted)
    font-family: inherit
    font-size: var(--fs-xs)
    font-weight: 500
    cursor: pointer
    white-space: nowrap

    &:hover
      color: var(--c-on-surface)

    &[aria-pressed="true"]
      border-color: var(--c-border)
      background: var(--c-surface-raised)
      color: var(--c-on-surface)
      font-weight: 600

  // Sticky 1-row shelf header directly below the context bar
  .shelf-bar
    position: sticky
    top: var(--header-h)
    z-index: 6
    display: flex
    align-items: center
    justify-content: space-between
    gap: var(--sp-2)
    height: 44px
    margin: 0 calc(-1 * var(--sp-3))
    padding: 0 var(--sp-3)
    border-bottom: 1px solid var(--c-border-subtle)
    background: var(--c-surface)

  .shelf-head-title
    display: flex
    align-items: baseline
    gap: var(--sp-2)
    min-width: 0

  .shelf-title
    color: var(--c-on-surface)
    font-size: var(--fs-sm)
    font-weight: 600
    white-space: nowrap

  .shelf-count
    color: var(--c-muted)
    font-size: var(--fs-xs)
    font-variant-numeric: tabular-nums
    white-space: nowrap
    overflow: hidden
    text-overflow: ellipsis

  .shelf-tools
    display: flex
    align-items: center
    gap: 6px
    flex-shrink: 0

  .shelf-add-kf
    height: 28px
    padding: 0 10px
    font-size: var(--fs-xs)
    white-space: nowrap

  .reorder-btn
    width: 28px
    height: 28px
    border: 1px solid var(--c-border)
    background: var(--c-surface-raised)
    color: var(--c-muted)

    &:hover:not(:disabled)
      color: var(--c-on-surface)
      background: var(--c-hover-1)

    &[aria-pressed="true"]
      border-color: var(--c-accent)
      background: var(--c-accent-subtle)
      color: var(--c-accent-ink)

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
    flex: 1 1 0
    min-height: 0
    min-width: 0

    &[hidden]
      display: none

  .create-bar
    display: flex
    align-items: center
    justify-content: space-between
    gap: var(--sp-2)
    min-height: 40px
    padding-bottom: var(--sp-2)
    border-bottom: 1px solid var(--c-border-subtle)
    flex-shrink: 0

  .create-heading
    margin: 0
    color: var(--c-on-surface)
    font-size: var(--fs-sm)
    font-weight: 600

  .clear-btn
    height: 28px
    padding: 0 10px
    font-size: var(--fs-xs)
    white-space: nowrap

  .order-body
    display: flex
    flex-direction: column
    flex: 1 1 0
    gap: var(--sp-3)
    min-height: 0
    padding: var(--sp-3) 2px var(--sp-4) 0
    overflow-y: auto
    overscroll-behavior: contain

    > *
      flex-shrink: 0

  .form-card
    display: flex
    flex-direction: column
    gap: var(--sp-3)
    padding: var(--sp-3) var(--sp-4)
    border: 1px solid var(--c-border)
    border-radius: var(--radius-lg)
    background: var(--c-surface-raised)
    min-width: 0

  .form-card-head
    display: flex
    flex-wrap: wrap
    align-items: center
    justify-content: space-between
    gap: var(--sp-2)

  .form-card-title
    margin: 0
    color: var(--c-on-surface)
    font-size: var(--fs-sm)
    font-weight: 600
    line-height: 1.3

  .form-card-note
    color: var(--c-muted)
    font-size: var(--fs-xs)
    font-variant-numeric: tabular-nums

  .field-group
    display: flex
    flex-direction: column
    gap: 5px

  .field-label
    color: var(--c-on-surface)
    font-size: var(--fs-xs)
    font-weight: 500
    line-height: 1.3

  .field-sub
    color: var(--c-muted)
    font-weight: 400

  .order-footer
    display: flex
    align-items: center
    justify-content: space-between
    gap: var(--sp-3)
    flex-shrink: 0
    margin: 0 calc(-1 * var(--sp-4))
    padding: 10px var(--sp-4)
    border-top: 1px solid var(--c-border)
    background: var(--c-wash-base)

  .order-summary
    min-width: 0
    overflow: hidden
    color: var(--c-muted)
    font-size: var(--fs-xs)
    font-variant-numeric: tabular-nums
    text-overflow: ellipsis
    white-space: nowrap

  .submit-btn
    flex-shrink: 0
    min-height: 38px
    padding: 8px 20px
    font-size: var(--fs-sm)
    white-space: nowrap

  .bridge-banner
    display: flex
    align-items: center
    gap: var(--sp-2)
    padding: 6px var(--sp-2) 6px var(--sp-3)
    border: 1px solid var(--c-accent)
    border-radius: var(--radius-md)
    background: var(--c-accent-subtle)
    color: var(--c-accent-ink)
    font-size: var(--fs-xs)
    font-weight: 600

    .mini
      margin-left: auto
      width: 26px
      height: 26px
      color: inherit

  .screen
    min-width: 0
    scroll-margin-top: calc(var(--header-h) + var(--sp-4))
    --room: max(160px, calc(100dvh - var(--header-h) - 2 * var(--sp-5) - 140px))

  textarea
    width: 100%
    padding: var(--sp-2) var(--sp-3)
    border: 1px solid var(--c-border)
    border-radius: var(--radius-sm)
    background: var(--c-input)
    color: var(--c-on-surface)
    font: inherit
    font-size: var(--fs-sm)
    line-height: 1.55
    resize: vertical

    &::placeholder
      color: var(--c-muted)

  .slots
    display: grid
    grid-template-columns: repeat(auto-fill, minmax(136px, 1fr))
    gap: var(--sp-2)

  .dance-media
    display: flex
    flex-direction: column
    gap: var(--sp-2)
    padding: var(--sp-2) var(--sp-3)
    border: 1px solid var(--c-border-subtle)
    border-radius: var(--radius-md)
    background: var(--c-surface)

  .media-row
    display: flex
    align-items: center
    gap: var(--sp-2)
    min-width: 0

  .media-label
    flex: 0 0 3.5em
    color: var(--c-muted)
    font-size: var(--fs-xs)
    white-space: nowrap

  .media-input
    flex: 1 1 0
    min-width: 0
    padding: var(--sp-1) var(--sp-2)
    border: 1px solid var(--c-border)
    border-radius: var(--radius-sm)
    background: var(--c-input)
    color: var(--c-on-surface)
    font-size: var(--fs-sm)

    &::placeholder
      color: var(--c-muted)

  .media-offset
    flex: 0 0 5.2em
    min-width: 0
    padding: var(--sp-1) var(--sp-2)
    border: 1px solid var(--c-border)
    border-radius: var(--radius-sm)
    background: var(--c-input)
    color: var(--c-on-surface)
    font-size: var(--fs-xs)
    font-variant-numeric: tabular-nums

    &::placeholder
      color: var(--c-muted)

  .media-chip
    display: flex
    flex: 1 1 0
    align-items: center
    gap: var(--sp-1)
    min-width: 0
    padding: 2px var(--sp-2)
    border: 1px solid var(--c-accent)
    border-radius: var(--radius-sm)
    background: var(--c-accent-subtle)
    color: var(--c-on-surface)
    font-size: var(--fs-xs)

  .media-name
    flex: 1 1 0
    min-width: 0
    overflow: hidden
    text-overflow: ellipsis
    white-space: nowrap

  .media-pick
    flex-shrink: 0
    padding: 4px 10px
    font-size: var(--fs-xs)
    white-space: nowrap

  .speech-bar
    display: flex
    flex-wrap: wrap
    align-items: center
    gap: var(--sp-1) var(--sp-2)
    min-width: 0
    padding: 6px var(--sp-2)
    border: 1px solid var(--c-border)
    border-radius: var(--radius-md)
    background: var(--c-surface)
    color: var(--c-on-surface)
    font-size: var(--fs-xs)

    .mini
      flex-shrink: 0
      width: 28px
      height: 28px

  .speech-icon
    display: inline-flex
    flex-shrink: 0
    color: var(--c-accent-ink)

  .speech-summary
    flex: 1 1 10em
    min-width: 0
    overflow: hidden
    text-overflow: ellipsis
    white-space: nowrap
    font-variant-numeric: tabular-nums

  .options
    display: flex
    flex-wrap: wrap
    align-items: center
    gap: var(--sp-2) var(--sp-4)

  fieldset
    display: flex
    flex-wrap: wrap
    align-items: center
    gap: 5px
    min-width: 0
    margin: 0
    padding: 0
    border: none

  legend
    float: left
    margin-right: var(--sp-2)
    padding: 0
    color: var(--c-muted)
    font-size: var(--fs-xs)
    font-weight: 500

  .kind
    display: inline-flex
    flex-wrap: wrap
    align-items: center
    gap: 2px
    padding: 2px
    border: 1px solid var(--c-border)
    border-radius: var(--radius-sm)
    background: var(--c-surface)

    legend
      position: absolute
      width: 1px
      height: 1px
      margin: 0
      overflow: hidden
      clip-path: inset(50%)
      white-space: nowrap

    label span
      padding: 3px 10px
      border: 1px solid transparent
      border-radius: 4px
      background: transparent
      color: var(--c-muted)
      font-size: var(--fs-xs)
      font-weight: 500

    label:hover span
      background: var(--c-hover-1)
      color: var(--c-on-surface)

    label input:checked + span
      border-color: var(--c-border)
      background: var(--c-surface-raised)
      color: var(--c-on-surface)
      font-weight: 600

  fieldset label
    cursor: pointer

    input
      position: absolute
      opacity: 0
      pointer-events: none

    span
      display: block
      padding: 3px 10px
      border: 1px solid var(--c-border)
      border-radius: var(--radius-sm)
      background: var(--c-surface)
      color: var(--c-muted)
      font-size: var(--fs-xs)
      font-variant-numeric: tabular-nums
      line-height: 1.45
      white-space: nowrap

    &:hover span
      background: var(--c-hover-1)
      color: var(--c-on-surface)

    input:checked + span
      border-color: var(--c-accent)
      background: var(--c-accent-subtle)
      color: var(--c-accent-ink)
      font-weight: 600

    input:focus-visible + span
      outline: 2px solid var(--c-accent)
      outline-offset: 2px

  .models
    min-width: 0

    label span
      max-width: 16em
      overflow: hidden
      text-overflow: ellipsis

  .all-models
    padding: 3px 10px
    border: 1px dashed var(--c-border)
    border-radius: var(--radius-sm)
    background: transparent
    color: var(--c-muted)
    font-family: inherit
    font-size: var(--fs-xs)
    line-height: 1.45
    cursor: pointer
    white-space: nowrap

    &:hover
      background: var(--c-hover-1)
      color: var(--c-on-surface)

    &[aria-pressed="true"]
      border-style: solid
      border-color: var(--c-accent)
      background: var(--c-accent-subtle)
      color: var(--c-accent-ink)
      font-weight: 600

  .more
    padding-top: var(--sp-2)
    border-top: 1px solid var(--c-border-subtle)
    color: var(--c-muted)
    font-size: var(--fs-xs)

    summary
      width: fit-content
      cursor: pointer
      font-variant-numeric: tabular-nums

  .more-body
    display: flex
    flex-direction: column
    gap: var(--sp-2)
    margin-top: var(--sp-2)
    color: var(--c-on-surface)

    .seed
      display: flex
      align-items: center
      gap: var(--sp-2)
      font-size: var(--fs-xs)

      input
        width: 12em
        padding: var(--sp-1) var(--sp-2)
        border: 1px solid var(--c-border)
        border-radius: var(--radius-sm)
        background: var(--c-input)
        color: var(--c-on-surface)
        font-size: var(--fs-xs)
        font-variant-numeric: tabular-nums

    .direct
      display: flex
      align-items: center
      gap: var(--sp-2)
      color: var(--c-muted)
      font-size: var(--fs-xs)
      cursor: pointer

      input
        accent-color: var(--c-accent)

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

  .export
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

  .refmod-form
    display: flex
    flex-direction: column
    gap: var(--sp-3)

    .confirm
      margin: 0

  .refmod-field
    display: flex
    flex-direction: column
    gap: var(--sp-1)
    font-size: var(--fs-sm)
    color: var(--c-muted)

    input
      padding: var(--sp-2)
      border: 1px solid var(--c-border)
      border-radius: var(--radius-sm)
      background: var(--c-surface)
      color: var(--c-on-surface)
      font-size: var(--fs-md)
      font-family: inherit

  .ref-videos-strip
    display: flex
    flex-wrap: wrap
    gap: var(--sp-2)
    margin-top: var(--sp-2)

  .ref-video-chip
    display: inline-flex
    align-items: center
    gap: 6px
    max-width: 100%
    padding: 4px 8px
    background: var(--c-surface)
    border: 1px solid var(--c-border)
    border-radius: var(--radius-sm)
    font-size: var(--fs-xs)

  .ref-video-tag
    font-weight: 600
    color: var(--c-accent-ink)
    flex-shrink: 0

  .ref-video-meta
    color: var(--c-muted)
    flex-shrink: 0

  .ref-video-audio
    display: inline-flex
    align-items: center
    gap: 4px
    color: var(--c-muted)
    cursor: pointer
    flex-shrink: 0

  .num
    font-variant-numeric: tabular-nums
</style>
