<script>
  import SegmentedControl from '#lib/components/ui/SegmentedControl.svelte';
  import { icon } from '#lib/components/ui/icons.js';

  let {
    items = [],
    activeValue = '',
    onSelect = () => {},
    hasActiveFilters = false,
    onClearAll = () => {},
    children = null
  } = $props();

  let options = $derived(
    items.map((item) => ({
      value: item.value ?? item.id,
      label: item.label
    }))
  );
</script>

<div class="c-filter-bar">
  {#if options.length > 0}
    <div class="c-filter-bar__island">
      <SegmentedControl {options} value={activeValue} onChange={onSelect} />
    </div>
  {/if}

  {#if children || hasActiveFilters}
    <div class="c-filter-bar__controls">
      {#if children}
        {@render children()}
      {/if}

      {#if hasActiveFilters}
        <button
          type="button"
          class="c-filter-bar__btn c-filter-bar__clear"
          onclick={onClearAll}
          title="Tüm filtreleri sıfırla"
        >
          {@html icon('close', 12)}
          <span>Filtreleri Temizle</span>
        </button>
      {/if}
    </div>
  {/if}
</div>
