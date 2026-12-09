<script>
  import ActionMenu from '#lib/components/features/menus/ActionMenu.svelte';

  let {
    monthName,
    menus = [],
    monthsTR = [],
    selectedMenuIds = new Set(),
    isBulkProcessing = false,
    onToggleSelectMenu = () => {},
    onToggleSelectAllMonth = () => {},
    onBulkStatus = () => {},
    onEditItems = () => {},
    onEditBot = () => {},
    onSingleStatus = () => {}
  } = $props();

  let pendingMenus = $derived(menus.filter((m) => m.status === 'pending'));
  let approvedCount = $derived(menus.filter((m) => m.status === 'approved').length);
  let rejectedCount = $derived(menus.filter((m) => m.status === 'rejected').length);
  let selectedInMonth = $derived(menus.filter((m) => selectedMenuIds.has(m.id)));
  let allSelectedInMonth = $derived(menus.length > 0 && selectedInMonth.length === menus.length);
</script>

<div class="u-mb-lg">
  <div class="admin-month-header">
    <div class="admin-month-title-group">
      <h4 class="u-color-accent-primary">{monthName}</h4>
      <span class="u-text-xs u-color-muted">
        {menus.length} Menü ({pendingMenus.length} Bekleyen, {approvedCount} Onaylı,
        {rejectedCount} Reddedildi)
      </span>
    </div>
    <div class="admin-month-actions">
      {#if selectedInMonth.length > 0}
        <button
          type="button"
          class="btn btn--sm btn--success btn--squish"
          disabled={isBulkProcessing}
          onclick={() => onBulkStatus(selectedInMonth, 'approved')}
        >
          Seçilenleri Onayla ({selectedInMonth.length})
        </button>
        <button
          type="button"
          class="btn btn--sm btn--danger btn--squish"
          disabled={isBulkProcessing}
          onclick={() =>
            onBulkStatus(
              selectedInMonth,
              'rejected',
              null,
              `Seçilen ${selectedInMonth.length} menüyü reddetmek istediğinize emin misiniz?`
            )}
        >
          Seçilenleri Reddet ({selectedInMonth.length})
        </button>
      {:else}
        {#if pendingMenus.length > 0}
          <button
            type="button"
            class="btn btn--sm btn--success btn--squish"
            disabled={isBulkProcessing}
            onclick={() =>
              onBulkStatus(pendingMenus, 'approved', 'Bu ayda onay bekleyen menü bulunamadı.')}
          >
            Bekleyenleri Onayla ({pendingMenus.length})
          </button>
        {/if}
        <button
          type="button"
          class="btn btn--sm btn--danger btn--squish"
          disabled={isBulkProcessing}
          onclick={() =>
            onBulkStatus(
              menus,
              'rejected',
              null,
              `Bu aydaki ${menus.length} menünün tamamını reddetmek istediğinize emin misiniz?`
            )}
        >
          Tümünü Reddet
        </button>
      {/if}
    </div>
  </div>

  <div class="admin-table-wrapper">
    <table class="admin-table admin-table--hybrid">
      <thead>
        <tr>
          <th>
            <div class="u-flex u-items-center u-gap-xs">
              <input
                type="checkbox"
                checked={allSelectedInMonth}
                onchange={() => onToggleSelectAllMonth(menus)}
                title="Tümünü seç / kaldır"
                aria-label="Bu aydaki tüm menüleri seç"
              />
              <span>Tarih</span>
            </div>
          </th>
          <th>Öğün</th>
          <th>Durum</th>
          <th>Bot yorumu</th>
          <th class="col-actions">Aksiyonlar</th>
        </tr>
      </thead>
      <tbody>
        {#each menus as menu (menu.id)}
          {@const [, m, d] = menu.date.split('-')}
          <tr data-id={menu.id}>
            <td>
              <div class="u-flex u-items-center u-gap-xs">
                <input
                  type="checkbox"
                  checked={selectedMenuIds.has(menu.id)}
                  onchange={() => onToggleSelectMenu(menu.id)}
                  aria-label="Menü seç"
                />
                <div class="admin-table-cell--primary">
                  {parseInt(d, 10)}
                  {monthsTR[parseInt(m, 10) - 1]}
                </div>
              </div>
            </td>
            <td><span class="admin-table-cell--secondary">{menu.meal_type}</span></td>
            <td>
              <span
                class="c-badge c-badge--{menu.status === 'approved'
                  ? 'success'
                  : menu.status === 'rejected'
                    ? 'danger'
                    : 'warning'} c-badge--sm"
              >
                <span
                  >{menu.status === 'approved'
                    ? 'Onaylandı'
                    : menu.status === 'rejected'
                      ? 'Reddedildi'
                      : 'Bekliyor'}</span
                >
              </span>
            </td>
            <td>
              <div class="admin-table-cell--meta u-text-sm" title={menu.bot_commentary || ''}>
                <span class="u-hidden-desktop u-text-xs u-color-muted u-mr-xs">Bot yorumu:</span>
                {#if menu.bot_commentary}
                  {menu.bot_commentary.substring(0, 30) +
                    (menu.bot_commentary.length > 30 ? '...' : '')}
                {:else}
                  <span class="u-color-muted">Yok</span>
                {/if}
              </div>
            </td>
            <td class="col-actions">
              <ActionMenu
                items={[
                  { label: 'Yemekleri Düzenle', onClick: () => onEditItems(menu) },
                  { label: 'Bot yorumunu Düzenle', onClick: () => onEditBot(menu) },
                  ...(menu.status !== 'approved'
                    ? [
                        {
                          label: 'Onayla',
                          class: 'u-color-text-success',
                          onClick: () => onSingleStatus(menu.id, 'approved')
                        }
                      ]
                    : []),
                  ...(menu.status !== 'rejected'
                    ? [
                        {
                          label: 'Reddet',
                          class: 'u-color-text-danger',
                          onClick: () => onSingleStatus(menu.id, 'rejected')
                        }
                      ]
                    : [])
                ]}
              />
            </td>
          </tr>
        {/each}
      </tbody>
    </table>
  </div>
</div>
