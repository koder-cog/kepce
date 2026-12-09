<script>
  import { onMount } from 'svelte';
  import { api } from '$lib/api/index.js';
  import { icon } from '$lib/components/ui/icons.js';
  import { showToast } from '$lib/components/ui/toast.js';
  import DbTableBrowser from '$lib/components/features/moderation/DbTableBrowser.svelte';
  import DbSqlConsole from '$lib/components/features/moderation/DbSqlConsole.svelte';

  let activeTab = $state('browser');
  let tables = $state([]);
  let isTablesLoading = $state(true);
  let selectedTable = $state(null);
  let tableData = $state(null);
  let isDataLoading = $state(false);
  let currentPage = $state(1);
  let limit = $state(25);

  async function loadTables() {
    isTablesLoading = true;
    try {
      tables = await api.getDatabaseTables();
      if (tables.length > 0 && !selectedTable) {
        selectTable(tables[0].name, 1);
      }
    } catch (err) {
      showToast(err.message || 'Tablo listesi yüklenemedi.', 'error');
    } finally {
      isTablesLoading = false;
    }
  }

  async function selectTable(tableName, page = 1) {
    selectedTable = tableName;
    currentPage = page;
    isDataLoading = true;
    try {
      tableData = await api.getTableData(tableName, { page, limit });
    } catch (err) {
      showToast(err.message || 'Tablo verileri yüklenemedi.', 'error');
    } finally {
      isDataLoading = false;
    }
  }

  function handlePageChange(newPage) {
    if (selectedTable) {
      selectTable(selectedTable, newPage);
    }
  }

  onMount(() => {
    loadTables();
  });
</script>

<svelte:head>
  <title>Veritabanı Konsolu - Moderasyon - Kepçe</title>
</svelte:head>

<div class="admin-header u-mb-lg">
  <div>
    <h2 class="admin-title">Veritabanı Konsolu</h2>
    <p class="admin-subtitle">PostgreSQL tablo gezgini ve kontrollü SQL yürütücü</p>
  </div>

  <div class="coverage-filters">
    <button
      type="button"
      class="btn btn--squish"
      class:btn--primary={activeTab === 'browser'}
      class:btn--secondary={activeTab !== 'browser'}
      onclick={() => (activeTab = 'browser')}
    >
      {@html icon('cards', 16)}
      Tablo Gezgini
    </button>
    <button
      type="button"
      class="btn btn--squish"
      class:btn--primary={activeTab === 'sql'}
      class:btn--secondary={activeTab !== 'sql'}
      onclick={() => (activeTab = 'sql')}
    >
      {@html icon('code', 16)}
      SQL Konsolu
    </button>
  </div>
</div>

{#if activeTab === 'browser'}
  <DbTableBrowser
    {tables}
    {isTablesLoading}
    {selectedTable}
    {tableData}
    {isDataLoading}
    {currentPage}
    {limit}
    onSelectTable={selectTable}
    onPageChange={handlePageChange}
  />
{:else}
  <DbSqlConsole />
{/if}
