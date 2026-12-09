<script>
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
    <div class="u-flex u-items-center u-gap-xs">
      <select
        class="c-modal__input u-text-xs u-py-2xs u-px-xs"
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
          class="u-bg-transparent u-border-none u-color-muted u-cursor-pointer u-text-xs"
          onclick={onRemoveSlot}
          title="Bu sırayı kaldır"
        >
          Sırayı Sil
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
          class="u-bg-transparent u-border-none u-color-muted u-cursor-pointer u-font-bold"
          onclick={onRemovePrimary}
          title="Yemeği kaldır"
        >
          ×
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
          <span class="admin-slot-dish-tag admin-slot-dish-tag--alt">Alternatif</span>
          {#if alt.category}
            <span class="admin-slot-dish-tag">{alt.category}</span>
          {/if}
        </div>
        <button
          type="button"
          class="u-bg-transparent u-border-none u-color-muted u-cursor-pointer u-font-bold"
          onclick={() => onRemoveAlternative(alt.id)}
          title="Alternatifi kaldır"
        >
          ×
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
      {isActiveSlot && activeTarget.isAlternative ? 'Alternatif Aranıyor...' : '+ Alternatif Ekle'}
    </button>
    {#if slot.primary}
      <button
        type="button"
        class="btn btn--2xs btn--ghost btn--squish"
        onclick={() => onSetTarget(false)}
      >
        {isActiveSlot && !activeTarget.isAlternative ? 'Asıl Değiştiriliyor...' : 'Asıl Değiştir'}
      </button>
    {/if}
  </div>
</div>
