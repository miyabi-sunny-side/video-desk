<script lang="ts">
  import Icon from "./Icon.svelte";
  import Modal from "./Modal.svelte";
  import { loadTheme, saveTheme, type ThemeChoice } from "./theme";

  let { onclose }: { onclose: () => void } = $props();

  let choice = $state<ThemeChoice>(loadTheme());

  const options: { value: ThemeChoice; label: string; icon: string }[] = [
    { value: "system", label: "自動", icon: "monitor" },
    { value: "light", label: "ライト", icon: "sun" },
    { value: "dark", label: "ダーク", icon: "moon" },
  ];

  // 選択してもモーダルは閉じない: テーマの変化をその場で目視確認させる
  // (DESIGN.md, Theme settings modal)。
  function choose(value: ThemeChoice) {
    choice = value;
    saveTheme(value);
  }
</script>

<Modal title="テーマ設定" {onclose}>
  <div class="choices" role="radiogroup" aria-label="テーマ">
    {#each options as option (option.value)}
      <button
        class="choice"
        class:selected={choice === option.value}
        type="button"
        role="radio"
        aria-checked={choice === option.value}
        data-autofocus={choice === option.value ? "" : undefined}
        onclick={() => choose(option.value)}
      >
        <Icon name={option.icon} />
        <span>{option.label}</span>
      </button>
    {/each}
  </div>
</Modal>
