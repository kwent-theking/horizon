# horizon_sync (NeoForge 1.21.1, server only)

Protocol: `docs/horizon-sync-protocol.md`. Status: written blind, not compiled or run.

## Что это / What it does

RU: серверный мод, который шлёт клиенту Horizon данные рецептов, точный порядок рецептов в меню
выбора (камнерез) и метаданные предметов. Каналы `horizon_sync:hello|begin|part|end`, все `optional()`,
отправка только если у игрока есть канал. Блобы строятся при старте сервера и при перезагрузке датапаков,
при входе игрока отправляется кэш.

EN: a server-only mod that sends the Horizon client recipe data, the exact recipe order of picking
menus (stonecutter) and item metadata. Channels are optional and only sent to clients that have them.
Blobs are built on server start and datapack reload; a join resends the cached bytes.

## Установка / Install

RU: положить jar в `mods/` сервера. Клиенты Java (с модом и без) не затронуты: каналы optional.
EN: drop the jar into the server `mods/`. Java clients are unaffected.

Build (CI, plain javac against the server classpath): `tools/neoforge_oracle.py` -> `build_sync(home)`.

## Consumer orders (kind 2)

All three consumers run the same lookup, `RecipeManager.getRecipesFor(RecipeType.STONECUTTING,
new SingleRecipeInput(stack), level)`, with no filtering or re-sorting, so the same list is sent under
each consumer id:

- `minecraft:stonecutter`: vanilla `StonecutterMenu.setupRecipeList`. There are no Minecraft sources in
  `mod-sources`; only the mappings (`mojang-1.21.1-client_mappings.txt` line 91032 area) confirm
  `setupRecipeList` / `createRecipeInput(Container) -> SingleRecipeInput`. The lookup itself is from
  memory of vanilla 1.21.1: unverified here.
- `sophisticatedbackpacks:stonecutter_upgrade`: `core-2446-BlockConverterRecipeContainer.java:120`
  (`RecipeHelper.getRecipesOfType(...)`) -> `core-2446-RecipeHelper.java:323-324` (`getRecipesFor`);
  `core-2446-StonecutterRecipeContainer.java` `filterAndSortRecipes` returns the list unchanged.
- `ae2:pattern_stonecutting`: `ae2-19.2.18/src/main/java/appeng/menu/me/items/PatternEncodingTermMenu.java:506-513`
  (`updateStonecuttingRecipes`, `getRecipesFor(RecipeType.STONECUTTING, ...)`).

Lists are computed server-side with the overworld as `Level`. Recipes whose match depends on the level
(none in vanilla) would differ per level. Only inputs that appear in a stonecutting ingredient are listed.

## Known gaps

- Shape (tag 3) only for vanilla `ShapedRecipe`; NeoForge 1.21.1 has no `IShapedRecipe` (not in its sources), so mod shaped recipes with their own class carry no shape.
- Creative search order (kind 3) is built server-side via `CreativeModeTabs.tryRebuildTabContents`; if that fails every item gets 0.
- `displayTest = "IGNORE_SERVER_VERSION"` follows the contract; NeoForge 1.21.1 may ignore it (payloads are optional anyway).
- v2 data (fluids, chances, extra outputs, Waystones config) is not sent.
