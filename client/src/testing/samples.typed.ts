// The samples of the desk's answers (samples/*.json) put into the types the page reads them
// as: `npm run check` fails where the desk answers in a shape src/lib/api.ts does not say.
// Nothing runs this file. Answers without a body (204, pictures) have nothing to check.
import type {
  DepotPicture,
  Export,
  Holding,
  Info,
  Job,
  Label,
  Listing,
  Translation,
  Written,
} from "../lib/api";
import cancelled from "./samples/cancelled.json";
import chosen from "./samples/chosen.json";
import chosenSecond from "./samples/chosen.second.json";
import chosenStillFourth from "./samples/chosen.still-fourth.json";
import chosenThird from "./samples/chosen.third.json";
import jobsTakes from "./samples/jobs.takes.json";
import jobsTakesAdopted from "./samples/jobs.takes-adopted.json";
import jobsTakesAdoptedMaking from "./samples/jobs.takes-adopted-making.json";
import jobsTakesAllMade from "./samples/jobs.takes-all-made.json";
import jobsTakesMade from "./samples/jobs.takes-made.json";
import jobsTakesOneLeft from "./samples/jobs.takes-one-left.json";
import jobsTakesStopping from "./samples/jobs.takes-stopping.json";
import jobsTakesUnadopted from "./samples/jobs.takes-unadopted.json";
import takeStopping from "./samples/take-stopping.json";
import chosenFiveSecond from "./samples/chosen.five-second.json";
import chosenFiveThird from "./samples/chosen.five-third.json";
import chosenFourThird from "./samples/chosen.four-third.json";
import chosenThreeSecond from "./samples/chosen.three-second.json";
import chosenThreeThird from "./samples/chosen.three-third.json";
import deletedMaking from "./samples/deleted.making.json";
import jobsDeleting from "./samples/jobs.deleting.json";
import jobsSettledAlone from "./samples/jobs.settled-alone.json";
import jobsSettledOneMore from "./samples/jobs.settled-one-more.json";
import jobsSettledTwoMaking from "./samples/jobs.settled-two-making.json";
import jobsTakesFifthMaking from "./samples/jobs.takes-fifth-making.json";
import jobsTakesFive from "./samples/jobs.takes-five.json";
import jobsTakesThree from "./samples/jobs.takes-three.json";
import settledSecond from "./samples/settled.second.json";
import settledStopping from "./samples/settled.stopping.json";
import depot from "./samples/depot.json";
import depotNone from "./samples/depot.none.json";
import depotRefs from "./samples/depot.refs.json";
import depotZone from "./samples/depot.zone.json";
import exportStarted from "./samples/export-started.json";
import exportDone from "./samples/export.done.json";
import exportNone from "./samples/export.none.json";
import exportFailed from "./samples/export.failed.json";
import exportSending from "./samples/export.sending.json";
import exportDoneZone from "./samples/export.done-zone.json";
import labelsZoning from "./samples/labels.zoning.json";
import labelsZoneRefused from "./samples/labels.zone-refused.json";
import refusedExportRunning from "./samples/refused.export-running.json";
import refusedNameTaken from "./samples/refused.name-taken.json";
import holdLifted from "./samples/hold-lifted.json";
import holdPlaced from "./samples/hold-placed.json";
import hold from "./samples/hold.json";
import holdAgent from "./samples/hold.agent.json";
import info from "./samples/info.json";
import infoOne from "./samples/info.one.json";
import jobsCancelled from "./samples/jobs.cancelled.json";
import jobsDoneAgain from "./samples/jobs.done-again.json";
import jobsDone from "./samples/jobs.done.json";
import jobsFailedAgain from "./samples/jobs.failed-again.json";
import jobsFailedComfyui from "./samples/jobs.failed-comfyui.json";
import jobsFailed from "./samples/jobs.failed.json";
import jobsGenerating from "./samples/jobs.generating.json";
import jobsGeneratingSwapped from "./samples/jobs.generating-swapped.json";
import jobsPictures from "./samples/jobs.pictures.json";
import jobsQueued from "./samples/jobs.queued.json";
import jobsStill from "./samples/jobs.still.json";
import jobsStillAgain from "./samples/jobs.still-again.json";
import jobsStillFailed from "./samples/jobs.still-failed.json";
import jobsStillTakes from "./samples/jobs.still-takes.json";
import jobsStillTakesMaking from "./samples/jobs.still-takes-making.json";
import jobsStillTakesStopped from "./samples/jobs.still-takes-stopped.json";
import jobsThreeTakes from "./samples/jobs.three-takes.json";
import jobsThreeTakesChosen from "./samples/jobs.three-takes-chosen.json";
import jobsWritingTakes from "./samples/jobs.writing-takes.json";
import jobsSwapping from "./samples/jobs.swapping.json";
import jobsWaiting from "./samples/jobs.waiting.json";
import jobsWriting from "./samples/jobs.writing.json";
import labelAdded from "./samples/label-added.json";
import labelChanged from "./samples/label-changed.json";
import labels from "./samples/labels.json";
import moved from "./samples/moved.json";
import order from "./samples/order.json";
import ordered from "./samples/ordered.json";
import orderedRaw from "./samples/ordered.raw.json";
import orderedStill from "./samples/ordered.still.json";
import prompt from "./samples/prompt.json";
import promptLeftOut from "./samples/prompt.left-out.json";
import promptRefused from "./samples/prompt.refused.json";
import promptStill from "./samples/prompt.still.json";
import promptStillDiffers from "./samples/prompt.still-differs.json";
import promptStillQwen from "./samples/prompt.still-qwen.json";
import promptUnavailable from "./samples/prompt.unavailable.json";
import refused from "./samples/refused.json";
import refusedGone from "./samples/refused.gone.json";
import refusedGoneFirst from "./samples/refused.gone-first.json";
import settled from "./samples/settled.json";
import takeAdded from "./samples/take-added.json";
import translation from "./samples/translation.json";
import translationEn from "./samples/translation.en.json";
import translationFailed from "./samples/translation.failed.json";
import translationLost from "./samples/translation.lost.json";
import translationTooLong from "./samples/translation.too-long.json";

/** `T` as a JSON file is read: a string where `T` names one of some strings. */
type Read<T> = T extends string
  ? string
  : T extends (infer U)[]
    ? Read<U>[]
    : T extends object
      ? { [K in keyof T]: Read<T[K]> }
      : T;

export const checked = [
  info.body satisfies Read<Info>,
  infoOne.body satisfies Read<Info>,
  labels.body satisfies Read<{ labels: Label[] }>,
  labelAdded.body satisfies Read<Label>,
  labelChanged.body satisfies Read<Label>,
  depot.body satisfies Read<{ pictures: DepotPicture[] }>,
  depotNone.body satisfies Read<{ pictures: DepotPicture[] }>,
  depotRefs.body satisfies Read<{ pictures: DepotPicture[] }>,
  depotZone.body satisfies Read<{ pictures: DepotPicture[] }>,
  exportNone.body satisfies Read<{ export: Export | null }>,
  exportDone.body satisfies Read<{ export: Export | null }>,
  exportStarted.body satisfies Read<{ export: Export }>,
  exportFailed.body satisfies Read<{ export: Export | null }>,
  exportSending.body satisfies Read<{ export: Export | null }>,
  exportDoneZone.body satisfies Read<{ export: Export | null }>,
  labelsZoning.body satisfies Read<{ labels: Label[] }>,
  labelsZoneRefused.body satisfies Read<{ labels: Label[] }>,
  refusedExportRunning.body satisfies Read<{ error: string; message: string }>,
  refusedNameTaken.body satisfies Read<{ error: string; message: string }>,
  order.body satisfies Read<{ jobs: string[]; videos: string[] }>,
  refused.body satisfies Read<{
    error: string;
    message: string;
    slot: string | null;
  }>,
  refusedGone.body satisfies Read<{
    error: string;
    message: string;
    slot: string | null;
  }>,
  refusedGoneFirst.body satisfies Read<{
    error: string;
    message: string;
    slot: string | null;
  }>,
  ordered.body satisfies Read<Job>,
  orderedStill.body satisfies Read<Job>,
  orderedRaw.body satisfies Read<Job>,
  takeAdded.body satisfies Read<Job>,
  cancelled.body satisfies Read<Job>,
  chosen.body satisfies Read<Job>,
  chosenSecond.body satisfies Read<Job>,
  chosenStillFourth.body satisfies Read<Job>,
  chosenThird.body satisfies Read<Job>,
  takeStopping.body satisfies Read<Job>,
  chosenThreeSecond.body satisfies Read<Job>,
  chosenThreeThird.body satisfies Read<Job>,
  chosenFiveSecond.body satisfies Read<Job>,
  chosenFiveThird.body satisfies Read<Job>,
  chosenFourThird.body satisfies Read<Job>,
  settledSecond.body satisfies Read<Job>,
  settledStopping.body satisfies Read<Job>,
  deletedMaking.body satisfies Read<Job>,
  jobsTakesThree.body satisfies Read<Listing>,
  jobsTakesFifthMaking.body satisfies Read<Listing>,
  jobsTakesFive.body satisfies Read<Listing>,
  jobsSettledOneMore.body satisfies Read<Listing>,
  jobsSettledTwoMaking.body satisfies Read<Listing>,
  jobsSettledAlone.body satisfies Read<Listing>,
  jobsDeleting.body satisfies Read<Listing>,
  jobsTakes.body satisfies Read<Listing>,
  jobsTakesAdopted.body satisfies Read<Listing>,
  jobsTakesAdoptedMaking.body satisfies Read<Listing>,
  jobsTakesAllMade.body satisfies Read<Listing>,
  jobsTakesMade.body satisfies Read<Listing>,
  jobsTakesOneLeft.body satisfies Read<Listing>,
  jobsTakesStopping.body satisfies Read<Listing>,
  jobsTakesUnadopted.body satisfies Read<Listing>,
  settled.body satisfies Read<Job>,
  moved.body satisfies Read<Job>,
  jobsDone.body satisfies Read<Listing>,
  jobsDoneAgain.body satisfies Read<Listing>,
  jobsFailed.body satisfies Read<Listing>,
  jobsFailedAgain.body satisfies Read<Listing>,
  jobsFailedComfyui.body satisfies Read<Listing>,
  jobsWriting.body satisfies Read<Listing>,
  jobsWaiting.body satisfies Read<Listing>,
  jobsGenerating.body satisfies Read<Listing>,
  jobsGeneratingSwapped.body satisfies Read<Listing>,
  jobsQueued.body satisfies Read<Listing>,
  jobsCancelled.body satisfies Read<Listing>,
  jobsPictures.body satisfies Read<Listing>,
  jobsStill.body satisfies Read<Listing>,
  jobsStillTakes.body satisfies Read<Listing>,
  jobsStillTakesMaking.body satisfies Read<Listing>,
  jobsStillTakesStopped.body satisfies Read<Listing>,
  jobsThreeTakes.body satisfies Read<Listing>,
  jobsThreeTakesChosen.body satisfies Read<Listing>,
  jobsWritingTakes.body satisfies Read<Listing>,
  jobsStillAgain.body satisfies Read<Listing>,
  jobsStillFailed.body satisfies Read<Listing>,
  jobsSwapping.body satisfies Read<Listing>,
  prompt.body satisfies Read<Written>,
  promptStill.body satisfies Read<Written>,
  promptLeftOut.body satisfies Read<Written>,
  promptStillDiffers.body satisfies Read<Written>,
  promptStillQwen.body satisfies Read<Written>,
  promptRefused.body satisfies Read<{
    error: string;
    message: string;
    slot: string | null;
  }>,
  promptUnavailable.body satisfies Read<{ error: string; message: string }>,
  translation.body satisfies Read<Translation>,
  translationEn.body satisfies Read<Translation>,
  translationLost.body satisfies Read<Translation>,
  translationFailed.body satisfies Read<{ error: string; message: string }>,
  translationTooLong.body satisfies Read<{ error: string; message: string }>,
  hold.body satisfies Read<Holding>,
  holdAgent.body satisfies Read<Holding>,
  holdPlaced.body satisfies Read<Holding>,
  holdLifted.body satisfies Read<Holding>,
];
