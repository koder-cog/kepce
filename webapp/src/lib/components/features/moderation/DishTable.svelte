<script>
  import ActionMenu from '$lib/components/features/menus/ActionMenu.svelte';
  import { icon } from '$lib/components/ui/icons.js';

  let {
    dishes = [],
    sortState = { column: 'usage', asc: false },
    getCategoryLabel = () => '',
    getConstraintStyle = () => '',
    getDishActions = () => [],
    onSort = () => {},
    onInfo = () => {}
  } = $props();
</script>

<div class="admin-table-wrapper admin-table-wrapper--no-scroll">
  <table class="admin-table admin-table--hybrid" id="dish-table">
    <thead>
      <tr>
        <th
          class="sortable {sortState.column === 'name'
            ? sortState.asc
              ? 'sort-asc'
              : 'sort-desc'
            : ''}"
          onclick={() => onSort('name')}
        >
          Yemek ismi
        </th>
        <th
          class="sortable {sortState.column === 'category'
            ? sortState.asc
              ? 'sort-asc'
              : 'sort-desc'
            : ''}"
          onclick={() => onSort('category')}
        >
          Kategori
        </th>
        <th>Kısıtlamalar</th>
        <th
          class="sortable {sortState.column === 'usage'
            ? sortState.asc
              ? 'sort-asc'
              : 'sort-desc'
            : ''}"
          onclick={() => onSort('usage')}
        >
          Kullanım
        </th>
        <th class="col-actions">Aksiyonlar</th>
      </tr>
    </thead>
    <tbody>
      {#each dishes as dish (dish.id)}
        <tr data-id={dish.id}>
          <td>
            <div class="admin-table-cell--primary">{dish.name}</div>
            {#if dish.aliases?.length > 0}
              {#if dish.aliases.length === 1}
                <div class="u-text-xs u-color-text-muted u-mt-xs">
                  Bağlı: {dish.aliases[0].name}
                </div>
              {:else}
                <!-- svelte-ignore a11y_click_events_have_key_events -->
                <!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
                <details
                  class="admin-aliases-expander u-mt-xs u-cursor-pointer"
                  onclick={(e) => e.stopPropagation()}
                >
                  <summary class="u-text-xs u-color-text-muted u-font-medium admin-aliases-summary">
                    {dish.aliases.length} Bağlantı {@html icon('chevronDown', 12)}
                  </summary>
                  <div
                    class="u-pl-md u-mt-xs u-text-xs u-color-text-muted u-flex u-flex-col u-gap-xs admin-aliases-list"
                  >
                    {#each dish.aliases as a}
                      <div class="u-flex u-items-center u-justify-between">
                        <span>{a.name}</span>
                        <span>ID: {a.id}</span>
                      </div>
                    {/each}
                  </div>
                </details>
              {/if}
            {/if}
          </td>
          <td><span class="admin-table-cell--secondary">{getCategoryLabel(dish.category)}</span></td
          >
          <td>
            {#if dish.constraints && dish.constraints.length > 0}
              <span class="admin-table-cell--pill-group">
                {#each dish.constraints as constraint}
                  <span class="admin-table-cell--pill" style={getConstraintStyle(constraint)}
                    >{constraint}</span
                  >
                {/each}
              </span>
            {:else}
              <span class="u-text-muted">-</span>
            {/if}
          </td>
          <td><span class="admin-table-cell--meta">{dish.usage_count} kez</span></td>
          <td class="col-actions">
            <div class="u-flex u-items-center u-gap-xs u-justify-end">
              <button class="btn-icon" onclick={() => onInfo(dish)} aria-label="Detayları Gör">
                {@html icon('info', 16)}
              </button>
              <ActionMenu items={getDishActions(dish)} />
            </div>
          </td>
        </tr>
      {/each}
    </tbody>
  </table>
</div>
