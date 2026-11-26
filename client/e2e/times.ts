// A reporter that tells where the time of each test goes:
//   npx playwright test --reporter=list,./e2e/times.ts
// It writes times.json beside what the run wrote (TIMES names another file): for every test, its seconds
// split into what the helpers that make a state took (the steps named "prep:…", by name),
// the expectations, opening a page, fixed waits, requests to the API, the other calls of
// the page, the hooks and the browser's context; and how many expectations it ran outside
// and inside the helpers.
import { writeFileSync } from "node:fs";
import { join } from "node:path";

import { RUN } from "../playwright.config";
import type {
  Reporter,
  TestCase,
  TestResult,
  TestStep,
} from "@playwright/test/reporter";

type Use =
  | "prep"
  | "expect"
  | "open"
  | "wait"
  | "api"
  | "action"
  | "hook"
  | "context"
  | "other";

interface Row {
  title: string;
  file: string;
  repeat: number;
  status: string;
  seconds: number;
  uses: Record<Use, number>;
  /** Seconds of each helper, by its name. */
  preps: Record<string, number>;
  /** How many times each helper ran. */
  prepCalls: Record<string, number>;
  /** Expectations outside the helpers: what the test looks at. */
  expects: number;
  /** Expectations inside the helpers. */
  prepExpects: number;
}

const blank = (): Record<Use, number> => ({
  prep: 0,
  expect: 0,
  open: 0,
  wait: 0,
  api: 0,
  action: 0,
  hook: 0,
  context: 0,
  other: 0,
});

/** What a call of the page's API is spent on, by the title of its step. */
function apiUse(title: string): Use {
  if (/^(Navigate|Reload|Go back|Go forward)/.test(title)) {
    return "open";
  }
  if (/^Wait for timeout/.test(title)) {
    return "wait";
  }
  if (/^(GET|POST|PUT|PATCH|DELETE|HEAD)\b/.test(title)) {
    return "api";
  }
  return "action";
}

function countExpects(steps: TestStep[]): number {
  return steps.reduce(
    (n, step) =>
      n + (step.category === "expect" ? 1 : 0) + countExpects(step.steps),
    0,
  );
}

/** Adds the time of `steps` to `row`, going into the steps that only group others. */
function walk(steps: TestStep[], row: Row) {
  for (const step of steps) {
    const seconds = step.duration / 1000;
    if (step.category === "hook" && /^(Before|After) Hooks$/.test(step.title)) {
      // the browser's context and page, and the hooks the file declares
      let hooks = 0;
      for (const inner of step.steps) {
        if (inner.category === "hook") {
          hooks += inner.duration / 1000;
          row.prepExpects += countExpects(inner.steps);
        }
      }
      row.uses.hook += hooks;
      row.uses.context += Math.max(0, seconds - hooks);
    } else if (step.category === "hook") {
      row.uses.hook += seconds;
    } else if (step.category === "fixture") {
      row.uses.context += seconds;
    } else if (
      step.category === "test.step" &&
      step.title.startsWith("prep:")
    ) {
      const name = step.title.slice("prep:".length);
      row.uses.prep += seconds;
      row.preps[name] = (row.preps[name] ?? 0) + seconds;
      row.prepCalls[name] = (row.prepCalls[name] ?? 0) + 1;
      row.prepExpects += countExpects(step.steps);
    } else if (step.category === "test.step") {
      const before = sum(row.uses);
      walk(step.steps, row);
      // what the step did between the calls it holds
      row.uses.other += Math.max(0, seconds - (sum(row.uses) - before));
    } else if (step.category === "expect") {
      row.uses.expect += seconds;
      row.expects += 1 + countExpects(step.steps);
    } else if (step.category === "pw:api") {
      row.uses[apiUse(step.title)] += seconds;
    } else {
      row.uses.other += seconds;
    }
  }
}

const sum = (uses: Record<Use, number>) =>
  Object.values(uses).reduce((a, b) => a + b, 0);

export default class Times implements Reporter {
  private rows: Row[] = [];

  onTestEnd(test: TestCase, result: TestResult) {
    const row: Row = {
      title: test.titlePath().slice(3).join(" › "),
      file: test.location.file.split("/").pop() ?? "",
      repeat: test.repeatEachIndex,
      status: result.status,
      seconds: result.duration / 1000,
      uses: blank(),
      preps: {},
      prepCalls: {},
      expects: 0,
      prepExpects: 0,
    };
    walk(result.steps, row);
    row.uses.other += Math.max(0, row.seconds - sum(row.uses));
    this.rows.push(row);
  }

  onEnd() {
    const out = process.env.TIMES ?? join(RUN, "times.json");
    writeFileSync(out, JSON.stringify(this.rows, null, 1));
    const total = blank();
    for (const row of this.rows) {
      for (const use of Object.keys(total) as Use[]) {
        total[use] += row.uses[use];
      }
    }
    const shown = (Object.keys(total) as Use[])
      .map((use) => `${use} ${total[use].toFixed(1)}`)
      .join(", ");
    console.log(
      `times: ${this.rows.length} tests, ${sum(total).toFixed(1)} s (${shown}) → ${out}`,
    );
  }

  printsToStdio() {
    return false;
  }
}
