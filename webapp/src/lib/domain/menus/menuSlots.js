/**
 * Slot grouping and payload helpers for the menu editor modal.
 */

export function emptyMenuSlot(orderIndex = 0) {
  return { order_index: orderIndex, package_name: 'NORMAL', primary: null, alternatives: [] };
}

export function groupMenuDishesToSlots(dishes) {
  const map = new Map();
  for (const d of dishes || []) {
    const idx = d.order_index ?? 0;
    const key = `${idx}::${d.package_name ?? 'NORMAL'}`;
    if (!map.has(key)) {
      map.set(key, {
        order_index: idx,
        package_name: d.package_name ?? 'NORMAL',
        primary: null,
        alternatives: []
      });
    }
    const slot = map.get(key);
    if (d.is_alternative) slot.alternatives.push(d);
    else slot.primary = d;
  }

  const sorted = Array.from(map.values()).sort(
    (a, b) => a.order_index - b.order_index || a.package_name.localeCompare(b.package_name)
  );
  return sorted.length > 0 ? sorted : [emptyMenuSlot(0)];
}

export function buildMenuItemsPayload(slots) {
  const items = [];
  slots.forEach((slot, sIdx) => {
    const pkg = slot.package_name || 'NORMAL';
    if (slot.primary) {
      items.push({
        dish_id: slot.primary.id,
        order_index: sIdx,
        is_alternative: false,
        package_name: pkg
      });
    }
    if (slot.alternatives?.length > 0) {
      slot.alternatives.forEach((alt) => {
        items.push({
          dish_id: alt.id,
          order_index: sIdx,
          is_alternative: true,
          package_name: pkg
        });
      });
    }
  });
  return items;
}

export const MONTHS_TR = [
  'Ocak',
  'Şubat',
  'Mart',
  'Nisan',
  'Mayıs',
  'Haziran',
  'Temmuz',
  'Ağustos',
  'Eylül',
  'Ekim',
  'Kasım',
  'Aralık'
];

export function groupMenusByCityMonth(menus) {
  return menus.reduce((acc, menu) => {
    const city = menu.city?.name || 'Bilinmeyen Şehir';
    const [y, m] = menu.date.split('-');
    const monthKey = `${y}-${m}`;
    if (!acc[city]) acc[city] = {};
    if (!acc[city][monthKey]) acc[city][monthKey] = [];
    acc[city][monthKey].push(menu);
    return acc;
  }, {});
}

export function sortGroupedMenus(groupedMenus) {
  return Object.entries(groupedMenus)
    .sort(([cityA], [cityB]) => cityA.localeCompare(cityB, 'tr'))
    .map(([city, monthsObj]) => {
      const sortedMonths = Object.entries(monthsObj)
        .sort(([monthA], [monthB]) => monthB.localeCompare(monthA))
        .map(([monthKey, menus]) => {
          const [y, m] = monthKey.split('-');
          const monthName = `${MONTHS_TR[parseInt(m, 10) - 1]} ${y}`;
          return { monthKey, monthName, menus };
        });
      return { city, months: sortedMonths };
    });
}

export function sliceDisplayedMenus(sortedGrouped, displayLimit) {
  let count = 0;
  const result = [];
  for (const cityGroup of sortedGrouped) {
    if (count >= displayLimit) break;
    const monthsToTake = cityGroup.months.slice(0, displayLimit - count);
    result.push({ city: cityGroup.city, months: monthsToTake });
    count += monthsToTake.length;
  }
  return result;
}

export async function fetchBreakfastTemplateSlots(api) {
  const templateItems = ['Haşlanmış Yumurta', 'Beyaz Peynir', 'Siyah Zeytin', 'Reçel', 'Ekmek'];
  const newSlots = [];
  for (let i = 0; i < templateItems.length; i++) {
    const itemQuery = templateItems[i];
    let dishMatch = null;
    try {
      const results = await api.getDishStats(itemQuery);
      if (results && results.length > 0) {
        dishMatch =
          results.find((d) => d.name.toLowerCase().includes(itemQuery.toLowerCase())) || results[0];
      }
    } catch {}

    if (dishMatch) {
      newSlots.push({
        order_index: i,
        package_name: 'NORMAL',
        primary: dishMatch,
        alternatives: []
      });
    }
  }
  return newSlots;
}
