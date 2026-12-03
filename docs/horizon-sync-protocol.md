# horizon_sync protocol v1 (draft, untested)

A server-only NeoForge 1.21.1 helper mod (`horizon_sync`) sends the Horizon client the data
the 767 server never sends it in a usable form: the recipe list, the exact per-input recipe
order that recipe-picking menus index by, and item metadata. Java clients are unaffected.

## Rules both sides keep

- Server-only mod: `displayTest = "IGNORE_SERVER_VERSION"`, no registry entries, no blocks or items.
- Every payload is registered `optional()` in the play phase and sent only when
  `player.connection.hasChannel(type)`. The Horizon client mirrors the server's channel list in
  `neoforge:register`, so it receives them; Java NeoForge clients without the mod never do.
- The server builds the blobs once (server start and every datapack reload) and caches the bytes.
  A join only resends the cached bytes.
- Strings: VarInt byte length + UTF-8 (Minecraft `writeUtf`). VarInt is Minecraft's.
- Item references are item registry names (`namespace:path`), never numeric ids.
- Each part payload carries at most 256 KiB of blob bytes.

## Payloads (all clientbound)

| Channel | Body |
|---|---|
| `horizon_sync:hello` | VarInt protocol (=1), String mod version, VarInt revision |
| `horizon_sync:begin` | VarInt revision, u8 kind, VarInt total byte length, VarInt part count |
| `horizon_sync:part` | VarInt revision, u8 kind, VarInt part index, VarInt length + bytes |
| `horizon_sync:end` | VarInt revision, u8 kind, 32 bytes SHA-256 of the whole blob |

Per kind the client concatenates the parts of one revision in index order, checks the length and
the SHA-256, then decodes and swaps the result in atomically. A `begin` for the same kind drops an
unfinished one. Anything malformed is dropped whole; the previous complete blob stays.
Client caps: blob ≤ 64 MiB, parts ≤ 1024, strings ≤ 32767 bytes.

## Blob kinds

### 1: recipes

```
VarInt nameCount, nameCount × String item name          (index table)
VarInt recipeCount
recipeCount × { VarInt entryLength, entry bytes }        (skip an entry by its length)
entry: String recipe id, String recipe type id, VarInt fieldCount,
       fieldCount × { VarInt tag, VarInt length, bytes }  (skip unknown tags by length)
```

| Tag | Field |
|---|---|
| 1 | ingredients: VarInt slots, per slot VarInt n + n × VarInt name index (empty slot: n = 0) |
| 2 | result: the 767 `ItemStack.OPTIONAL_STREAM_CODEC` bytes of `getResultItem(registryAccess)` |
| 3 | shape: VarInt width, VarInt height (shaped crafting only) |
| 4 | result fallback: VarInt name index, VarInt count (always sent with tag 2) |
| 5 | serializer id: String |
| 16–31 | reserved for v2: fluids, chances, extra outputs, processing time |

Recipes come in `RecipeManager` order. A recipe whose ingredients or result throw is sent with
the fields that worked; the error is logged server side.

### 2: recipe orders (exact server order of recipe-picking menus)

```
VarInt nameCount, nameCount × String item name
VarInt listCount
listCount × { String consumer, VarInt input name index, VarInt n, n × String recipe id }
```

The server calls the same lookup each consumer's menu calls, once per input item that can match,
and records the result in that order. The selection index a menu sends is the position in this list.

| Consumer | Menu |
|---|---|
| `minecraft:stonecutter` | vanilla `StonecutterMenu` |
| `sophisticatedbackpacks:stonecutter_upgrade` | Sophisticated Backpacks stonecutter upgrade |
| `ae2:pattern_stonecutting` | AE2 pattern encoding terminal, stonecutting mode |

Checked against the sources (see the mod's README): all three run the identical lookup, so the
server sends the same list under each consumer id. Tag 3 (shape) is sent for vanilla `ShapedRecipe`
only; NeoForge 1.21.1 has no `IShapedRecipe`. Orders are only listed for inputs that appear in a
stonecutting ingredient.

A consumer whose order differs from the vanilla lookup gets its own list; one the server mod
cannot reproduce exactly is left out and listed in the mod's README.

### 3: item metadata

```
VarInt count
count × { String item name, String description id, VarInt creative search order + 1 (0 = unknown) }
```

The creative order comes from building the search tab on the server inside try/catch; any failure
leaves it 0 for every item.

## v2 (not in v1)

Waystones/Balm effective config and warp requirements; fluids, chances and extra outputs of mod
processing recipes (tags 16–31).
