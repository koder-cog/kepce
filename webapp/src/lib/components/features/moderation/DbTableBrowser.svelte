<script>
  import { api } from '#lib/api/index.js';
  import Loader from '#lib/components/ui/Loader.svelte';
  import EmptyState from '#lib/components/ui/EmptyState.svelte';
  import Pagination from '#lib/components/ui/Pagination.svelte';
  import Modal from '#lib/components/ui/Modal.svelte';
  import { icon } from '#lib/components/ui/icons.js';
  import { showToast } from '#lib/components/ui/toast.js';

  let {
    tables = [],
    isTablesLoading = false,
    selectedTable = null,
    tableData = null,
    isDataLoading = false,
    currentPage = 1,
    limit = 25,
    onSelectTable = () => {},
    onPageChange = () => {}
  } = $props();

  let tableSearch = $state('');
  let editModal = $state(null);
  let deleteModal = $state(null);

  let filteredTables = $derived.by(() => {
    if (!tableSearch.trim()) return tables;
    const q = tableSearch.trim().toLowerCase();
    return tables.filter((t) => t.name.toLowerCase().includes(q));
  });

  function openEditCellModal(row, column) {
    if (!tableData || tableData.primary_keys.length === 0) {
      showToast(
        'Tabloda birincil anahtar bulunmadığı için doğrudan düzenleme yapılamaz.',
        'warning'
      );
      return;
    }

    const pkCol = tableData.primary_keys[0];
    const pkVal = row[pkCol];
    const currentVal = row[column.name];
    const initialVal =
      currentVal !== null && currentVal !== undefined
        ? typeof currentVal === 'object'
          ? JSON.stringify(currentVal)
          : String(currentVal)
        : '';

    editModal = {
      tableName: tableData.table_name,
      pkCol,
      pkVal,
      column,
      value: initialVal,
      saving: false
    };
  }

  async function submitEditCell() {
    if (!editModal) return;
    editModal.saving = true;
    const { tableName, pkCol, pkVal, column, value: rawVal } = editModal;
    try {
      let parsedVal = rawVal;
      if (column.data_type.includes('json')) {
        try {
          parsedVal = JSON.parse(rawVal);
        } catch {
          parsedVal = rawVal;
        }
      } else if (column.data_type.includes('bool')) {
        parsedVal = rawVal.toLowerCase() === 'true';
      } else if (column.data_type.includes('int') || column.data_type.includes('numeric')) {
        const num = Number(rawVal);
        if (!Number.isNaN(num)) parsedVal = num;
      }

      await api.updateTableRow(tableName, pkCol, pkVal, column.name, parsedVal);
      showToast('Kayıt güncellendi.', 'success');
      editModal = null;
      onSelectTable(tableName, currentPage);
    } catch (err) {
      showToast(err.message || 'Güncelleme hatası.', 'error');
      editModal.saving = false;
    }
  }

  function promptDeleteRow(row) {
    if (!tableData || tableData.primary_keys.length === 0) {
      showToast('Tabloda birincil anahtar bulunmadığı için doğrudan satır silinemez.', 'warning');
      return;
    }

    const pkCol = tableData.primary_keys[0];
    deleteModal = {
      tableName: tableData.table_name,
      pkCol,
      pkVal: row[pkCol],
      deleting: false
    };
  }

  async function confirmDeleteRow() {
    if (!deleteModal) return;
    deleteModal.deleting = true;
    const { tableName, pkCol, pkVal } = deleteModal;
    try {
      await api.deleteTableRow(tableName, pkCol, pkVal);
      showToast('Satır silindi.', 'danger');
      deleteModal = null;
      onSelectTable(tableName, currentPage);
    } catch (err) {
      showToast(err.message || 'Silme hatası.', 'error');
      deleteModal.deleting = false;
    }
  }
</script>

<div class="db-console-layout">
  <aside class="db-table-list">
    <div class="u-mb-sm">
      <input
        type="text"
        class="input input--sm u-width-full"
        placeholder="Tablo ara..."
        bind:value={tableSearch}
      />
    </div>

    {#if isTablesLoading}
      <div class="u-p-md u-flex u-flex-center">
        <Loader size={24} />
      </div>
    {:else}
      {#each filteredTables as table (table.name)}
        <button
          type="button"
          class="db-table-item"
          class:db-table-item--active={selectedTable === table.name}
          onclick={() => onSelectTable(table.name, 1)}
        >
          <span>{table.name}</span>
          <span class="u-color-muted u-text-xs">
            {table.estimated_rows.toLocaleString('tr-TR')}
          </span>
        </button>
      {/each}
    {/if}
  </aside>

  <div class="db-main-content">
    {#if isDataLoading}
      <div class="stats-placeholder">
        <Loader size={40} />
      </div>
    {:else if tableData}
      {@const defaultEditCol =
        tableData.columns.find((c) => !c.is_primary_key) || tableData.columns[0]}
      <div class="u-flex u-flex-justify-between u-flex-align-center u-mb-md">
        <div class="u-flex u-flex-align-center u-gap-sm">
          <h3 class="u-text-base u-color-text u-font-mono">
            {tableData.table_name}
          </h3>
          <span class="badge badge--neutral">
            Toplam: {tableData.total_rows.toLocaleString('tr-TR')} satır
          </span>
        </div>

        <button
          class="btn btn--secondary btn--sm btn--squish"
          onclick={() => onSelectTable(tableData.table_name, currentPage)}
          title="Yenile"
        >
          {@html icon('refresh', 14)}
          Yenile
        </button>
      </div>

      <div
        class="admin-table-wrapper"
        role="region"
        aria-label="{tableData.table_name} Veri Tablosu"
      >
        <table class="admin-table">
          <thead>
            <tr>
              <th class="col-actions">İşlem</th>
              {#each tableData.columns as col}
                <th>
                  <span class:u-color-primary={col.is_primary_key}>
                    {col.name}
                  </span>
                  {#if col.is_primary_key}
                    <span class="badge badge--primary u-ml-xs">PK</span>
                  {/if}
                </th>
              {/each}
            </tr>
          </thead>
          <tbody>
            {#if tableData.rows.length === 0}
              <tr>
                <td
                  colspan={tableData.columns.length + 1}
                  class="u-text-center u-p-lg u-color-muted"
                >
                  Bu tabloda henüz kayıt bulunmuyor.
                </td>
              </tr>
            {:else}
              {#each tableData.rows as row, idx (idx)}
                <tr>
                  <td class="col-actions">
                    <button
                      type="button"
                      class="btn btn--secondary btn--sm btn--squish u-mr-xs"
                      onclick={() => openEditCellModal(row, defaultEditCol)}
                      title="Düzenle"
                    >
                      {@html icon('edit', 12)}
                    </button>
                    <button
                      type="button"
                      class="btn btn--danger btn--sm btn--squish"
                      onclick={() => promptDeleteRow(row)}
                      title="Sil"
                    >
                      {@html icon('trash', 12)}
                    </button>
                  </td>
                  {#each tableData.columns as col}
                    {@const val = row[col.name]}
                    <td
                      class="db-cell-mono"
                      title={val !== null && val !== undefined ? String(val) : 'NULL'}
                      ondblclick={() => openEditCellModal(row, col)}
                    >
                      {#if val === null || val === undefined}
                        <span class="u-color-muted">NULL</span>
                      {:else if typeof val === 'boolean'}
                        <span class:u-color-primary={val}>{val ? 'true' : 'false'}</span>
                      {:else if typeof val === 'object'}
                        <span>{JSON.stringify(val)}</span>
                      {:else}
                        <span>{String(val)}</span>
                      {/if}
                    </td>
                  {/each}
                </tr>
              {/each}
            {/if}
          </tbody>
        </table>
      </div>

      {#if Math.ceil(tableData.total_rows / limit) > 1}
        <Pagination
          page={currentPage}
          totalPages={Math.ceil(tableData.total_rows / limit)}
          totalItems={tableData.total_rows}
          {onPageChange}
        />
      {/if}
    {:else}
      <EmptyState
        iconName="cards"
        title="Tablo Seçilmedi"
        desc="İncelemek istediğiniz bir tabloyu sol menüden seçiniz."
      />
    {/if}
  </div>
</div>

{#if editModal}
  <Modal
    options={{ title: `${editModal.tableName} Satır Düzenleme`, iconHtml: icon('edit', 20) }}
    onClose={() => (editModal = null)}
  >
    {#snippet children()}
      <div class="u-mb-md">
        <p class="u-text-sm u-color-muted u-mb-xs">
          Birincil Anahtar ({editModal.pkCol}): <strong>{editModal.pkVal}</strong>
        </p>
        <p class="u-text-sm u-color-muted u-mb-md">
          Sütun: <strong>{editModal.column.name}</strong> ({editModal.column.data_type})
        </p>
        <label for="modal-edit-val" class="label u-text-xs">Yeni Değer</label>
        <textarea
          id="modal-edit-val"
          class="input u-width-full u-font-mono u-text-xs"
          rows="4"
          bind:value={editModal.value}></textarea>
      </div>
    {/snippet}
    {#snippet footer()}
      <button
        type="button"
        class="btn btn--secondary btn--squish"
        disabled={editModal.saving}
        onclick={() => (editModal = null)}
      >
        İptal
      </button>
      <button
        type="button"
        class="btn btn--primary btn--squish"
        disabled={editModal.saving}
        onclick={submitEditCell}
      >
        {editModal.saving ? 'Kaydediliyor...' : 'Kaydet'}
      </button>
    {/snippet}
  </Modal>
{/if}

{#if deleteModal}
  <Modal
    options={{ title: 'Satır Silinsin mi?', iconHtml: icon('trash', 20), iconColor: 'danger' }}
    onClose={() => (deleteModal = null)}
  >
    {#snippet children()}
      <p>
        <strong>{deleteModal.tableName}</strong> tablosundaki
        <code>{deleteModal.pkCol} = {deleteModal.pkVal}</code> satırı kalıcı olarak silinecektir. Bu işlem
        geri alınamaz.
      </p>
    {/snippet}
    {#snippet footer()}
      <button
        type="button"
        class="btn btn--secondary btn--squish"
        disabled={deleteModal.deleting}
        onclick={() => (deleteModal = null)}
      >
        Vazgeç
      </button>
      <button
        type="button"
        class="btn btn--danger btn--squish"
        disabled={deleteModal.deleting}
        onclick={confirmDeleteRow}
      >
        {deleteModal.deleting ? 'Siliniyor...' : 'Evet, Sil'}
      </button>
    {/snippet}
  </Modal>
{/if}
