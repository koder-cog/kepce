<script>
  import { tick } from 'svelte';
  import Modal from '#lib/components/ui/Modal.svelte';
  import SegmentedControl from '#lib/components/ui/SegmentedControl.svelte';
  import { icon } from '#lib/components/ui/icons.js';
  import { api } from '#lib/api/index.js';
  import { showToast } from '#lib/components/ui/toast.js';
  import MenuEditorRow from '#lib/components/features/moderation/MenuEditorRow.svelte';
  import {
    emptyMenuSlot,
    groupMenuDishesToSlots,
    buildMenuItemsPayload,
    fetchBreakfastTemplateSlots
  } from '#lib/domain/menus/menuSlots.js';

  let { menu = null, onClose = () => {}, onSaved = () => {} } = $props();

  let notice = $state('');
  let sourceType = $state('kepce-admin');
  let slots = $state([]);
  let activeTarget = $state({ slotIndex: 0, isAlternative: false });
  let searchQuery = $state('');
  let searchResults = $state([]);
  let isApplyingTemplate = $state(false);
  let searchTimeout;
  let loadToken = 0;
  let searchToken = 0;

  $effect(() => {
    if (!menu) {
      clearTimeout(searchTimeout);
      return;
    }
    notice = menu.notice || '';
    sourceType = menu.source_type || 'kepce-admin';
    searchQuery = '';
    searchResults = [];
    const token = ++loadToken;
    api
      .getMenuDishIds(menu.id)
      .then((dishes) => {
        if (token !== loadToken) return;
        slots = groupMenuDishesToSlots(dishes);
        activeTarget = { slotIndex: 0, isAlternative: false };
      })
      .catch(() => {
        if (token !== loadToken) return;
        slots = [emptyMenuSlot(0)];
        activeTarget = { slotIndex: 0, isAlternative: false };
        showToast('Yemekler yüklenemedi', 'error');
      });

    return () => clearTimeout(searchTimeout);
  });

  function handleSearchInput(e) {
    searchQuery = e.target.value;
    clearTimeout(searchTimeout);
    searchTimeout = setTimeout(async () => {
      const query = searchQuery.trim();
      if (!query) {
        searchResults = [];
        return;
      }
      const token = ++searchToken;
      try {
        const results = await api.getDishStats(query);
        if (token !== searchToken) return;
        searchResults = results;
      } catch (err) {
        console.error(err);
      }
    }, 300);
  }

  async function applyBreakfastTemplate() {
    if (
      slots.some((s) => s.primary) &&
      !confirm('Mevcut yemek sıraları standart kahvaltı şablonuyla değiştirilsin mi?')
    ) {
      return;
    }
    isApplyingTemplate = true;
    try {
      const newSlots = await fetchBreakfastTemplateSlots(api);
      if (newSlots.length > 0) {
        slots = newSlots;
        activeTarget = { slotIndex: 0, isAlternative: false };
        showToast(`${newSlots.length} kahvaltılık yemek şablondan yüklendi.`);
      } else {
        showToast('Kahvaltı yemekleri veritabanında arandı ancak eşleşme bulunamadı.', 'warning');
      }
    } catch (err) {
      showToast('Şablon uygulanırken hata oluştu: ' + err.message, 'error');
    } finally {
      isApplyingTemplate = false;
    }
  }

  function addNewSlot() {
    const nextIdx = slots.length;
    slots.push(emptyMenuSlot(nextIdx));
    activeTarget = { slotIndex: nextIdx, isAlternative: false };
  }

  function removeSlot(slotIndex) {
    slots = slots.filter((_, i) => i !== slotIndex);
    if (slots.length === 0) slots = [emptyMenuSlot(0)];
    activeTarget = {
      slotIndex: Math.min(activeTarget.slotIndex, slots.length - 1),
      isAlternative: false
    };
  }

  function setTargetForSlot(slotIndex, isAlternative) {
    activeTarget = { slotIndex, isAlternative };
    tick().then(() => {
      const el = document.getElementById('dish-search');
      if (el) {
        el.focus({ preventScroll: false });
        el.scrollIntoView({ behavior: 'smooth', block: 'center' });
      }
    });
  }

  function addDishToSlot(dish) {
    let { slotIndex, isAlternative } = activeTarget;
    if (slotIndex >= slots.length) {
      addNewSlot();
      slotIndex = slots.length - 1;
    }
    const currentSlot = slots[slotIndex];
    if (isAlternative) {
      if (!currentSlot.alternatives.find((a) => a.id === dish.id)) {
        currentSlot.alternatives.push(dish);
        showToast(`Alternatif olarak eklendi (Sıra ${slotIndex + 1})`);
      }
    } else {
      currentSlot.primary = dish;
      showToast(`Ana yemek olarak eklendi (Sıra ${slotIndex + 1})`);
    }
  }

  async function saveMenuDishes() {
    try {
      await api.updateMenuItems(menu.id, {
        items: buildMenuItemsPayload(slots),
        notice,
        source_type: sourceType
      });
      showToast('Menü yemekleri ve ayarları güncellendi!');
      onClose();
      onSaved();
    } catch (err) {
      showToast(err.message, 'error');
    }
  }
</script>

{#if menu}
  <Modal
    options={{
      title: 'Menü Yemeklerini & Ayarlarını Düzenle',
      iconHtml: icon('list', 24),
      variant: 'wide'
    }}
    {onClose}
  >
    {#snippet children()}
      <div class="menu-editor-grid">
        <div class="c-modal__form-group">
          <div class="u-flex u-items-center u-justify-between u-gap-xs u-mb-xs">
            <span class="c-modal__label u-mb-0">Yemek Sıraları</span>
            <div class="u-flex u-items-center u-gap-2xs">
              {#if menu?.meal_type === 'breakfast' || !slots.some((s) => s.primary)}
                <button
                  type="button"
                  class="btn btn--xs btn--secondary btn--squish"
                  disabled={isApplyingTemplate}
                  onclick={applyBreakfastTemplate}
                  title="Standart KYK kahvaltı ögelerini otomatik doldurur"
                >
                  {isApplyingTemplate ? 'Yükleniyor...' : 'Kahvaltı Şablonu'}
                </button>
              {/if}
              <button
                type="button"
                class="btn btn--xs btn--secondary btn--squish"
                onclick={addNewSlot}
                title="Yeni yemek sırası ekle"
              >
                + Sıra
              </button>
            </div>
          </div>
          <div class="c-boxed-list admin-slots-container">
            {#each slots as slot, sIdx}
              <MenuEditorRow
                {slot}
                index={sIdx}
                totalSlots={slots.length}
                {activeTarget}
                onPackageChange={(val) => {
                  if (slots[sIdx]) slots[sIdx].package_name = val;
                }}
                onRemoveSlot={() => removeSlot(sIdx)}
                onRemovePrimary={() => {
                  if (slots[sIdx]) slots[sIdx].primary = null;
                }}
                onRemoveAlternative={(altId) => {
                  if (slots[sIdx]) {
                    slots[sIdx].alternatives = slots[sIdx].alternatives.filter(
                      (a) => a.id !== altId
                    );
                  }
                }}
                onSetTarget={(isAlt) => setTargetForSlot(sIdx, isAlt)}
              />
            {/each}
          </div>
        </div>

        <div class="menu-editor-sidebar">
          <div class="c-modal__form-group">
            <div class="menu-editor-target">
              <span class="c-modal__label u-mb-0">
                Hedef: <strong>Sıra {activeTarget.slotIndex + 1}</strong>
              </span>
              <SegmentedControl
                value={activeTarget.isAlternative ? 'alt' : 'primary'}
                options={[
                  { value: 'primary', label: 'Asıl' },
                  { value: 'alt', label: 'Alternatif' }
                ]}
                onChange={(val) =>
                  (activeTarget = { ...activeTarget, isAlternative: val === 'alt' })}
              />
            </div>
            <div class="admin-search-wrapper">
              <input
                id="dish-search"
                type="text"
                class="c-modal__input"
                placeholder="Yemek ismi yaz..."
                aria-label="Yemek ara"
                value={searchQuery}
                oninput={handleSearchInput}
              />
            </div>
            {#if searchResults.length > 0}
              <div class="c-boxed-list admin-modal-search-results">
                {#each searchResults as d (d.id)}
                  <div class="c-list-row c-list-row--regular">
                    <button
                      type="button"
                      class="c-list-row__content menu-slot-row__trigger"
                      onclick={() => addDishToSlot(d)}
                    >
                      <span class="c-list-row__title">{d.name}</span>
                      <span class="c-list-row__desc">
                        ID: {d.id} | {d.category || 'Kategorisiz'}
                      </span>
                    </button>
                    <div class="c-list-row__actions">
                      <button
                        type="button"
                        class="btn btn--xs btn--primary btn--squish"
                        onclick={() => addDishToSlot(d)}
                      >
                        Ekle
                      </button>
                    </div>
                  </div>
                {/each}
              </div>
            {/if}
          </div>

          <hr class="admin-divider" />

          <div class="menu-editor-meta">
            <div class="menu-editor-meta__field">
              <label for="menu-notice" class="c-modal__label">Günün Özel Uyarısı</label>
              <input
                id="menu-notice"
                type="text"
                class="c-modal__input"
                placeholder="Örn: Numune tepsisinden derlenmiştir."
                bind:value={notice}
              />
              <span class="u-text-xs u-color-muted">
                Doluysa gün kutusunda sarı uyarı kartı gösterilir.
              </span>
            </div>

            <div class="menu-editor-meta__field">
              <label for="menu-source-type" class="c-modal__label">Kaynak Türü</label>
              <input
                id="menu-source-type"
                type="text"
                class="c-modal__input"
                placeholder="kepce-admin, kepce-kullanici, kepce-anonim..."
                bind:value={sourceType}
              />
            </div>
          </div>
        </div>
      </div>
    {/snippet}
    {#snippet footer()}
      <button type="button" class="btn btn--secondary btn--squish" onclick={onClose}>İptal</button>
      <button type="button" class="btn btn--primary btn--squish" onclick={saveMenuDishes}>
        Kaydet
      </button>
    {/snippet}
  </Modal>
{/if}
