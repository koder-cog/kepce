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
</script>

<div class="admin-slot-card {isActiveSlot ? 'admin-slot-card--active' : ''}">
  <div class="admin-slot-header">
    <span class="admin-slot-title">Sıra {index + 1}</span>
    <div class="admin-slot-controls">
      <select
        class="c-modal__input admin-slot-select"
        value={slot.package_name || 'NORMAL'}
        onchange={(e) => onPackageChange(e.currentTarget.value)}
        title="Paket"
      >
        <option value="NORMAL">NORMAL</option>
        <option value="ÇÖLYAK MENÜSÜ">ÇÖLYAK MENÜSÜ</option>
      </select>
      {#if totalSlots > 1}
        <button
          type="button"
          class="btn btn--2xs btn--ghost btn--squish submission-icon-btn"
          onclick={onRemoveSlot}
          title="Bu sırayı kaldır"
          aria-label="Sıra {index + 1} kaldır"
        >
          {@html icon('trash', 14)}
        </button>
      {/if}
    </div>
  </div>

  <div class="admin-slot-dishes">
    {#if slot.primary}
      <div class="admin-slot-dish-row">
        <div class="admin-slot-dish-info">
          <span class="u-font-bold">{slot.primary.name}</span>
          <span class="admin-slot-dish-tag">Asıl</span>
          {#if slot.primary.category}
            <span class="admin-slot-dish-tag">{slot.primary.category}</span>
          {/if}
        </div>
        <button
          type="button"
          class="btn btn--2xs btn--ghost btn--squish submission-icon-btn"
          onclick={onRemovePrimary}
          title="Yemeği kaldır"
          aria-label="Yemeği kaldır"
        >
          {@html icon('close', 14)}
        </button>
      </div>
    {:else}
      <div class="admin-slot-dish-row u-color-muted u-text-xs">
        <span>Asıl yemek atanmadı</span>
        <button
          type="button"
          class="btn btn--2xs btn--secondary btn--squish"
          onclick={() => onSetTarget(false)}
        >
          {isActiveSlot && !activeTarget.isAlternative ? 'Seçiliyor...' : 'Asıl Ata'}
        </button>
      </div>
    {/if}

    {#each slot.alternatives as alt}
      <div class="admin-slot-dish-row">
        <div class="admin-slot-dish-info">
          <span>{alt.name}</span>
          <span class="admin-slot-dish-tag admin-slot-dish-tag--alt">Alt</span>
          {#if alt.category}
            <span class="admin-slot-dish-tag">{alt.category}</span>
          {/if}
        </div>
        <button
          type="button"
          class="btn btn--2xs btn--ghost btn--squish submission-icon-btn"
          onclick={() => onRemoveAlternative(alt.id)}
          title="Alternatifi kaldır"
          aria-label="Alternatifi kaldır"
        >
          {@html icon('close', 14)}
        </button>
      </div>
    {/each}
  </div>

  <div class="admin-slot-actions">
    <button
      type="button"
      class="btn btn--2xs btn--ghost btn--squish"
      onclick={() => onSetTarget(true)}
    >
      {isActiveSlot && activeTarget.isAlternative ? 'Seçiliyor...' : '+ Alternatif'}
    </button>
    {#if slot.primary}
      <button
        type="button"
        class="btn btn--2xs btn--ghost btn--squish"
        onclick={() => onSetTarget(false)}
      >
        {isActiveSlot && !activeTarget.isAlternative ? 'Değiştiriliyor...' : 'Asıl Değiştir'}
      </button>
    {/if}
  </div>
</div>
