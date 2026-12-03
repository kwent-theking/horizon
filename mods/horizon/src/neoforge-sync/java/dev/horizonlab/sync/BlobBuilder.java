package dev.horizonlab.sync;

import com.mojang.logging.LogUtils;
import io.netty.buffer.Unpooled;
import java.util.ArrayList;
import java.util.LinkedHashMap;
import java.util.LinkedHashSet;
import java.util.List;
import java.util.Map;
import java.util.Set;
import java.util.function.Consumer;
import net.minecraft.core.RegistryAccess;
import net.minecraft.core.registries.BuiltInRegistries;
import net.minecraft.network.FriendlyByteBuf;
import net.minecraft.network.RegistryFriendlyByteBuf;
import net.minecraft.resources.ResourceLocation;
import net.minecraft.server.MinecraftServer;
import net.minecraft.world.item.CreativeModeTabs;
import net.minecraft.world.item.Item;
import net.minecraft.world.item.ItemStack;
import net.minecraft.world.item.crafting.Ingredient;
import net.minecraft.world.item.crafting.Recipe;
import net.minecraft.world.item.crafting.RecipeHolder;
import net.minecraft.world.item.crafting.RecipeType;
import net.minecraft.world.item.crafting.ShapedRecipe;
import net.minecraft.world.item.crafting.SingleRecipeInput;
import net.minecraft.world.item.crafting.StonecutterRecipe;
import org.slf4j.Logger;

/** Builds the three blob kinds of docs/horizon-sync-protocol.md from the running server. */
final class BlobBuilder {
    static final int KIND_RECIPES = 1;
    static final int KIND_ORDERS = 2;
    static final int KIND_ITEMS = 3;

    private static final Logger LOG = LogUtils.getLogger();

    /** The consumers whose menu runs the vanilla stonecutter lookup (sources in the README). */
    private static final List<String> STONECUTTER_CONSUMERS =
            List.of("minecraft:stonecutter", "sophisticatedbackpacks:stonecutter_upgrade", "ae2:pattern_stonecutting");

    private final MinecraftServer server;
    private final RegistryAccess access;

    BlobBuilder(MinecraftServer server) {
        this.server = server;
        this.access = server.registryAccess();
    }

    /** Item names in first-use order: the index table every blob starts with. */
    private static final class Names {
        private final Map<String, Integer> index = new LinkedHashMap<>();

        int of(Item item) {
            return of(BuiltInRegistries.ITEM.getKey(item).toString());
        }

        int of(String name) {
            Integer found = index.get(name);
            if (found != null) return found;
            index.put(name, index.size());
            return index.size() - 1;
        }

        void write(FriendlyByteBuf out) {
            out.writeVarInt(index.size());
            for (String name : index.keySet()) out.writeUtf(name);
        }
    }

    private record Field(int tag, byte[] body) {}

    private RegistryFriendlyByteBuf buffer() {
        return new RegistryFriendlyByteBuf(Unpooled.buffer(), access);
    }

    private static byte[] bytes(FriendlyByteBuf buf) {
        byte[] out = new byte[buf.readableBytes()];
        buf.readBytes(out);
        return out;
    }

    // ---- kind 1: recipes ----

    byte[] recipes() {
        Names names = new Names();
        List<byte[]> entries = new ArrayList<>();
        for (RecipeHolder<?> holder : server.getRecipeManager().getRecipes()) {
            try {
                entries.add(recipeEntry(holder, names));
            } catch (RuntimeException | LinkageError e) {
                LOG.warn("horizon_sync: recipe {} skipped", holder.id(), e);
            }
        }
        RegistryFriendlyByteBuf out = buffer();
        names.write(out);
        out.writeVarInt(entries.size());
        for (byte[] entry : entries) {
            out.writeVarInt(entry.length);
            out.writeBytes(entry);
        }
        return bytes(out);
    }

    private byte[] recipeEntry(RecipeHolder<?> holder, Names names) {
        Recipe<?> recipe = holder.value();
        ResourceLocation typeId = BuiltInRegistries.RECIPE_TYPE.getKey(recipe.getType());
        List<Field> fields = new ArrayList<>();
        field(fields, 1, holder, buf -> writeIngredients(buf, recipe, names));
        ItemStack result = resultOrNull(holder, recipe);
        if (result != null) {
            field(fields, 2, holder, buf -> ItemStack.OPTIONAL_STREAM_CODEC.encode(buf, result));
            field(fields, 4, holder, buf -> {
                buf.writeVarInt(names.of(result.getItem()));
                buf.writeVarInt(result.getCount());
            });
        }
        if (recipe instanceof ShapedRecipe shaped) {
            field(fields, 3, holder, buf -> {
                buf.writeVarInt(shaped.getWidth());
                buf.writeVarInt(shaped.getHeight());
            });
        }
        ResourceLocation serializerId = BuiltInRegistries.RECIPE_SERIALIZER.getKey(recipe.getSerializer());
        if (serializerId != null) field(fields, 5, holder, buf -> buf.writeUtf(serializerId.toString()));

        RegistryFriendlyByteBuf entry = buffer();
        entry.writeUtf(holder.id().toString());
        entry.writeUtf(typeId == null ? "" : typeId.toString());
        entry.writeVarInt(fields.size());
        for (Field f : fields) {
            entry.writeVarInt(f.tag());
            entry.writeVarInt(f.body().length);
            entry.writeBytes(f.body());
        }
        return bytes(entry);
    }

    private ItemStack resultOrNull(RecipeHolder<?> holder, Recipe<?> recipe) {
        try {
            return recipe.getResultItem(access);
        } catch (RuntimeException | LinkageError e) {
            LOG.warn("horizon_sync: recipe {} result unreadable", holder.id(), e);
            return null;
        }
    }

    private void field(List<Field> fields, int tag, RecipeHolder<?> holder, Consumer<RegistryFriendlyByteBuf> body) {
        try {
            RegistryFriendlyByteBuf buf = buffer();
            body.accept(buf);
            fields.add(new Field(tag, bytes(buf)));
        } catch (RuntimeException | LinkageError e) {
            LOG.warn("horizon_sync: recipe {} field {} left out", holder.id(), tag, e);
        }
    }

    private static void writeIngredients(FriendlyByteBuf buf, Recipe<?> recipe, Names names) {
        List<Set<Integer>> slots = new ArrayList<>();
        for (Ingredient ingredient : recipe.getIngredients()) {
            Set<Integer> indices = new LinkedHashSet<>();
            for (ItemStack stack : ingredient.getItems()) indices.add(names.of(stack.getItem()));
            slots.add(indices);
        }
        buf.writeVarInt(slots.size());
        for (Set<Integer> indices : slots) {
            buf.writeVarInt(indices.size());
            for (int index : indices) buf.writeVarInt(index);
        }
    }

    // ---- kind 2: recipe orders ----

    byte[] orders() {
        var level = server.overworld();
        var manager = server.getRecipeManager();
        Set<Item> inputs = new LinkedHashSet<>();
        for (var holder : manager.getAllRecipesFor(RecipeType.STONECUTTING)) {
            for (Ingredient ingredient : holder.value().getIngredients()) {
                for (ItemStack stack : ingredient.getItems()) inputs.add(stack.getItem());
            }
        }
        Names names = new Names();
        List<byte[]> lists = new ArrayList<>();
        for (Item input : inputs) {
            List<RecipeHolder<StonecutterRecipe>> found;
            try {
                found = manager.getRecipesFor(RecipeType.STONECUTTING, new SingleRecipeInput(new ItemStack(input)), level);
            } catch (RuntimeException | LinkageError e) {
                LOG.warn("horizon_sync: stonecutter lookup for {} failed", BuiltInRegistries.ITEM.getKey(input), e);
                continue;
            }
            if (found.isEmpty()) continue;
            for (String consumer : STONECUTTER_CONSUMERS) {
                RegistryFriendlyByteBuf list = buffer();
                list.writeUtf(consumer);
                list.writeVarInt(names.of(input));
                list.writeVarInt(found.size());
                for (RecipeHolder<StonecutterRecipe> recipe : found) list.writeUtf(recipe.id().toString());
                lists.add(bytes(list));
            }
        }
        RegistryFriendlyByteBuf out = buffer();
        names.write(out);
        out.writeVarInt(lists.size());
        for (byte[] list : lists) out.writeBytes(list);
        return bytes(out);
    }

    // ---- kind 3: item metadata ----

    byte[] items() {
        Map<Item, Integer> creativeOrder = creativeSearchOrder();
        List<Item> all = new ArrayList<>();
        for (Item item : BuiltInRegistries.ITEM) all.add(item);
        RegistryFriendlyByteBuf out = buffer();
        out.writeVarInt(all.size());
        for (Item item : all) {
            out.writeUtf(BuiltInRegistries.ITEM.getKey(item).toString());
            out.writeUtf(item.getDescriptionId());
            Integer order = creativeOrder.get(item);
            out.writeVarInt(order == null ? 0 : order + 1);
        }
        return bytes(out);
    }

    /** First-seen position of each item in the creative search tab; empty when it cannot be built here. */
    private Map<Item, Integer> creativeSearchOrder() {
        Map<Item, Integer> order = new LinkedHashMap<>();
        try {
            var features = server.getWorldData().getDataConfiguration().enabledFeatures();
            CreativeModeTabs.tryRebuildTabContents(features, true, access);
            for (ItemStack stack : CreativeModeTabs.searchTab().getSearchTabDisplayItems()) {
                order.putIfAbsent(stack.getItem(), order.size());
            }
        } catch (Throwable e) {
            LOG.warn("horizon_sync: creative search order unavailable, sending 0 for every item", e);
            order.clear();
        }
        return order;
    }
}
