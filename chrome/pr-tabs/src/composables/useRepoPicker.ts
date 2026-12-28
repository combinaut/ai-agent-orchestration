import { useAsyncState } from "@vueuse/core";
import { computed, ref, toValue, type MaybeRefOrGetter, type Ref } from "vue";
import { bareNumber, suggestedRepo } from "#/core";
import { failed } from "#/messages";
import type { Ask, RepoChoices, RepoName, RepoPicker } from "#/types";

function noop(): void {}

// load starts a fetch; ready waits for the current one, starting it when none has run.
function loadOnce(execute: () => Promise<unknown>): Pick<RepoPicker, "load" | "ready"> {
  let loading: Promise<void> | undefined;

  async function load(): Promise<void> {
    loading = execute().then(noop);
    await loading;
  }

  async function ready(): Promise<void> {
    await (loading ?? load());
  }

  return { load, ready };
}

function preselectedRepo(choices: RepoChoices | null, input: string): RepoName | null {
  const number = bareNumber(input);

  return number && choices
    ? suggestedRepo(choices.repos, number, { fallback: choices.selected, newest: choices.newest })
    : null;
}

async function loadChoices(ask: Ask): Promise<RepoChoices | null> {
  const reply = await ask({ type: "repos" });

  return failed(reply) || !reply.show ? null : reply;
}

async function refreshRepoNumbers(
  ask: Ask,
  choices: Ref<RepoChoices | null>,
  refreshFailed: Ref<boolean>,
): Promise<void> {
  const reply = await ask({ type: "repoNumbers" });

  if (!choices.value) {
    return;
  }

  if (failed(reply)) {
    refreshFailed.value = true;

    return;
  }

  refreshFailed.value = reply.guessUnavailable;
  choices.value = { ...choices.value, newest: reply.newest };
}

export function useRepoPicker(ask: Ask, input: MaybeRefOrGetter<string>): RepoPicker {
  const repo = ref<RepoName>("");
  const refreshFailed = ref(false);

  function handleChoicesLoaded(loaded: RepoChoices | null): void {
    if (loaded) {
      repo.value = loaded.selected;
      void refreshRepoNumbers(ask, choices, refreshFailed);
    }
  }

  const { state: choices, executeImmediate } = useAsyncState(() => loadChoices(ask), null, {
    immediate: false,
    onSuccess: handleChoicesLoaded,
  });

  const repos = computed(() => [...(choices.value?.repos ?? [])]);
  const available = computed(() => choices.value !== null);
  const guessUnavailable = computed(
    () => refreshFailed.value || (choices.value?.guessUnavailable ?? false),
  );
  const suggested = computed(() => preselectedRepo(choices.value, toValue(input)));

  function suggest(): void {
    if (suggested.value) {
      repo.value = suggested.value;
    }
  }

  const { load, ready } = loadOnce(executeImmediate);

  function pick(): void {
    void ask({ type: "pickRepo", repo: repo.value });
  }

  return { repos, repo, suggested, available, guessUnavailable, load, ready, suggest, pick };
}
