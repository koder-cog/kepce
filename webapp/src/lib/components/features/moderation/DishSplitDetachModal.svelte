<script>
  import Modal from '$lib/components/ui/Modal.svelte';
  import { icon } from '$lib/components/ui/icons.js';

  let {
    activeModal = null,
    selectedDish = null,
    splitDelimiter = $bindable('/'),
    getCategoryLabel = () => '',
    getConstraintStyle = () => '',
    onClose = () => {},
    onDetach = () => {},
    onSplit = () => {},
    onDelete = () => {}
  } = $props();
</script>

{#if activeModal === 'info' && selectedDish}
  <Modal
    options={{ title: `${selectedDish.name} Detayları`, iconHtml: icon('info', 24) }}
    {onClose}
  >
    {#snippet children()}
      <div class="u-mb-lg">
        <div>
          <div class="u-text-xs u-color-muted u-font-bold">KATEGORİ</div>
          <div class="u-mt-xs u-font-medium">{getCategoryLabel(selectedDish.category)}</div>
        </div>
        {#if selectedDish.constraints?.length > 0}
          <div class="u-mt-md">
            <div class="u-text-xs u-color-muted u-font-bold">KISITLAMALAR</div>
            <div class="admin-table-cell--pill-group u-mt-xs">
              {#each selectedDish.constraints as c}
                <span class="admin-table-cell--pill" style={getConstraintStyle(c)}>{c}</span>
              {/each}
            </div>
          </div>
        {/if}
      </div>
      <div class="u-mb-lg">
        <div class="u-text-xs u-color-muted u-font-bold u-mb-xs">METRİKLER</div>
        <div class="c-boxed-list">
          <div class="c-list-row u-flex u-justify-between u-items-center">
            <span class="u-text-sm u-color-muted u-font-medium">Kullanım</span>
            <span class="u-font-bold u-color-text">{selectedDish.usage_count} kez</span>
          </div>
          {#if selectedDish.weight}
            <div class="c-list-row u-flex u-justify-between u-items-center">
              <span class="u-text-sm u-color-muted u-font-medium">Porsiyon</span>
              <span class="u-font-bold u-color-text">{selectedDish.weight}</span>
            </div>
          {/if}
          {#if selectedDish.estimated_calories || selectedDish.calories}
            <div class="c-list-row u-flex u-justify-between u-items-center">
              <span class="u-text-sm u-color-muted u-font-medium">Kalori</span>
              <span class="u-font-bold u-color-text"
                >{selectedDish.estimated_calories || selectedDish.calories} kcal</span
              >
            </div>
          {/if}
        </div>
      </div>
    {/snippet}
    {#snippet footer()}
      <button type="button" class="btn btn--secondary" onclick={onClose}>Kapat</button>
    {/snippet}
  </Modal>
{:else if activeModal === 'detach' && selectedDish}
  <Modal options={{ title: 'Bağlantıları Ayır', iconHtml: icon('split', 24) }} {onClose}>
    {#snippet children()}
      {#if selectedDish.aliases}
        <div class="c-boxed-list u-mb-md">
          <div class="u-p-md admin-list-section-header">
            <p class="u-text-sm u-font-bold">Mevcut bağlantılar (takma adlar)</p>
            <p class="u-text-xs u-opacity-80 u-mt-xs">
              Bağlı takma adları bağımsız birer kayda dönüştürür.
            </p>
          </div>
          <div class="u-flex u-flex-col">
            {#each selectedDish.aliases as a}
              <div class="c-list-row admin-list-row--flush u-flex u-items-center u-justify-between">
                <div>
                  <span class="u-font-medium">{a.name}</span>
                  <span class="u-text-xs u-color-text-muted u-ml-xs">(ID: {a.id})</span>
                </div>
                <button
                  type="button"
                  class="btn btn--secondary btn--sm"
                  onclick={() => onDetach(a.id, a.name)}
                >
                  Ayır
                </button>
              </div>
            {/each}
          </div>
        </div>
      {/if}
    {/snippet}
    {#snippet footer()}
      <button type="button" class="btn btn--secondary" onclick={onClose}>Kapat</button>
    {/snippet}
  </Modal>
{:else if activeModal === 'split' && selectedDish}
  <Modal options={{ title: 'İsme göre böl', iconHtml: icon('split', 24) }} {onClose}>
    {#snippet children()}
      <div class="c-boxed-list">
        <div class="u-p-md admin-list-section-header">
          <p class="u-text-sm u-font-bold">İsme göre böl</p>
          <p class="u-text-xs u-opacity-80 u-mt-xs">
            Birleşik metinleri ayırarak yeni kayıtlar oluşturur.
          </p>
        </div>
        <div class="u-p-md">
          <p class="u-text-sm u-mb-md">
            <strong>{selectedDish.name}</strong> kaydını hangi karaktere göre böleceksiniz?
          </p>
          <div class="u-flex u-items-center u-gap-md">
            <input
              type="text"
              class="c-modal__input admin-input--narrow"
              bind:value={splitDelimiter}
            />
            <button type="button" class="btn btn--primary" onclick={onSplit}>İsme göre böl</button>
          </div>
        </div>
      </div>
    {/snippet}
    {#snippet footer()}
      <button type="button" class="btn btn--secondary" onclick={onClose}>Kapat</button>
    {/snippet}
  </Modal>
{:else if activeModal === 'delete' && selectedDish}
  <Modal
    options={{ title: 'Yemeği Sil', iconHtml: icon('trash', 24), iconColor: 'danger' }}
    {onClose}
  >
    {#snippet children()}
      <p>
        <strong>{selectedDish.name}</strong> adlı yemeği kalıcı olarak silmek üzeresiniz. Bu işlem geri
        alınamaz.
      </p>
    {/snippet}
    {#snippet footer()}
      <button type="button" class="btn btn--secondary" onclick={onClose}>İptal</button>
      <button type="button" class="btn btn--danger" onclick={onDelete}>Kalıcı sil</button>
    {/snippet}
  </Modal>
{/if}
