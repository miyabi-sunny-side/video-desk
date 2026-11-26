// Run once before the tests: the scenes of an earlier run were made by another binary.
import { forget } from "./rig";

export default function forgetScenes() {
  forget();
}
