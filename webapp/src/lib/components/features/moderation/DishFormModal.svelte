<script>
  import Modal from '#lib/components/ui/Modal.svelte';
  import Dropdown from '#lib/components/ui/Dropdown.svelte';
  import { icon } from '#lib/components/ui/icons.js';

  let {
    mode = null,
    dishState = $bindable({
      name: '',
      category: '',
      estimated_calories: null,
      is_celiac: false,
      is_vegan: false,
      is_vegetarian: false
    }),
    categoryConfig = {},
    onClose = () => {},
    onSubmit = () => {}
  } = $props();

  let isAdd = $derived(mode === 'add');
</script>

{#if mode === 'add' || mode === 'edit'}
  <Modal
    options={{
      title: isAdd ? 'Yeni Yemek Ekle' : 'Yemek Düzenle',
      ...(isAdd ? { iconHtml: icon('plus', 24) } : {})
    }}
    {onClose}
  >
    {#snippet children()}
      <div class="c-modal__form-group">
        <label for="dish-form-name" class="c-modal__label">Yemek ismi</label>
        <input id="dish-form-name" type="text" class="c-modal__input" bind:value={dishState.name} />
        {#if !isAdd}
          <p class="c-modal__help">
            İsim değişirse eski isim otomatik olarak bir takma ad olarak kaydedilir.
          </p>
        {/if}
      </div>

      <div class="c-modal__form-group">
        <div class="c-modal__label">Kategori</div>
        <Dropdown
          options={[
            { value: '', label: 'Belirtilmemiş' },
            ...Object.entries(categoryConfig).map(([k, v]) => ({ value: k, label: v.label }))
          ]}
          bind:value={dishState.category}
        />
      </div>

      <div class="c-modal__form-group">
        <label for="dish-form-calories" class="c-modal__label">Tahmini Kalori - kcal</label>
        <input
          id="dish-form-calories"
          type="number"
          min="0"
          max="9999"
          class="c-modal__input"
          bind:value={dishState.estimated_calories}
          placeholder="Bırakılabilir"
        />
      </div>

      <div class="c-modal__form-group">
        <div class="c-modal__label">Diyet Bayrakları</div>
        <div class="u-mt-xs admin-grid-half u-gap-xs">
          <label class="form-switch-row u-cursor-pointer u-py-xs">
            <input type="checkbox" class="c-input-hidden" bind:checked={dishState.is_celiac} />
            <div class="c-switch"><div class="c-switch__handle"></div></div>
            <span class="form-switch-row__text u-ml-sm">Çölyak uyumlu</span>
          </label>
          <label class="form-switch-row u-cursor-pointer u-py-xs">
            <input type="checkbox" class="c-input-hidden" bind:checked={dishState.is_vegan} />
            <div class="c-switch"><div class="c-switch__handle"></div></div>
            <span class="form-switch-row__text u-ml-sm">Vegan</span>
          </label>
          <label class="form-switch-row u-cursor-pointer u-py-xs">
            <input type="checkbox" class="c-input-hidden" bind:checked={dishState.is_vegetarian} />
            <div class="c-switch"><div class="c-switch__handle"></div></div>
            <span class="form-switch-row__text u-ml-sm">Vejetaryen</span>
          </label>
        </div>
      </div>
    {/snippet}
    {#snippet footer()}
      <button type="button" class="btn btn--secondary" onclick={onClose}>İptal</button>
      <button type="button" class="btn btn--primary" onclick={onSubmit}>
        {isAdd ? 'Ekle' : 'Değişiklikleri kaydet'}
      </button>
    {/snippet}
  </Modal>
{/if}
