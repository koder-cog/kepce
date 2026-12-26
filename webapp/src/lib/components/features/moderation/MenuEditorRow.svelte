<script>
  import { icon } from '#lib/components/ui/icons.js';

  let {
    slot,
    index,
    totalSlots = 1,
    activeTarget = { slotIndex: 0, isAlternative: false },
    onPackageChange = () => {},
    onRemoveSlot = () => {},
    onRemovePrimary = () => {},
    onRemoveAlternative = () => {},
    onSetTarget = () => {}
  } = $props();

  let isActiveSlot = $derived(activeTarget.slotIndex === index);
  let isActiveAlt = $derived(isActiveSlot && activeTarget.isAlternative);
  let isCeliac = $derived(slot.package_name === 'ÇÖLYAK MENÜSÜ');
</script>

<div
  class="c-list-row c-list-row--regular menu-slot-row {isActiveSlot ? 'menu-slot-row--active' : ''}"
>
  <div class="c-list-row__content">
    <button
      type="button"
      class="menu-slot-row__trigger"
      onclick={() => onSetTarget(false)}
      title="Asıl yemeği değiştirmek için tıkla"
    >
      <span class="c-list-row__title">
        {index + 1}. {slot.primary ? slot.primary.name : 'Asıl yemek seç'}
      </span>
      {#if slot.primary?.category}
        <span class="c-list-row__desc">{slot.primary.category}</span>
      {/if}
    </button>

    {#if slot.alternatives.length > 0}
      <div class="menu-slot-row__alts">
        {#each slot.alternatives as alt (alt.id)}
          <span class="c-badge-pill c-badge-pill--warning">
            <span>{alt.name}</span>
            <button
              type="button"
              class="menu-slot-row__alt-remove"
              onclick={() => onRemoveAlternative(alt.id)}
              title="Alternatifi kaldır"
              aria-label="{alt.name} kaldır"
            >
              {@html icon('close', 12)}
            </button>
          </span>
        {/each}
      </div>
    {/if}
  </div>

  <div class="c-list-row__actions">
    <button
      type="button"
      class="btn btn--xs {isCeliac ? 'btn--success' : 'btn--secondary'} btn--squish"
      onclick={() => onPackageChange(isCeliac ? 'NORMAL' : 'ÇÖLYAK MENÜSÜ')}
      title={isCeliac ? 'Normal pakete geçir' : 'Çölyak paketine geçir'}
    >
      {isCeliac ? 'Çölyak' : 'Normal'}
    </button>
    <button
      type="button"
      class="btn btn--xs {isActiveAlt ? 'btn--primary' : 'btn--secondary'} btn--squish"
      onclick={() => onSetTarget(true)}
      title="Bu sıraya alternatif yemek ekle"
    >
      + Alt
    </button>
    {#if slot.primary}
      <button
        type="button"
        class="btn-icon"
        onclick={onRemovePrimary}
        title="Asıl yemeği kaldır"
        aria-label="Asıl yemeği kaldır"
      >
        {@html icon('close', 14)}
      </button>
    {/if}
    {#if totalSlots > 1}
      <button
        type="button"
        class="btn-icon"
        onclick={onRemoveSlot}
        title="Sırayı sil"
        aria-label="Sıra {index + 1} sil"
      >
        {@html icon('trash', 14)}
      </button>
    {/if}
  </div>
</div>
