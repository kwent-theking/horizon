package dev.horizonlab.sync;

import com.mojang.logging.LogUtils;
import java.security.MessageDigest;
import java.security.NoSuchAlgorithmException;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.List;
import net.minecraft.network.protocol.common.custom.CustomPacketPayload;
import net.minecraft.server.MinecraftServer;
import net.minecraft.server.level.ServerPlayer;
import net.neoforged.bus.api.IEventBus;
import net.neoforged.fml.common.Mod;
import net.neoforged.neoforge.common.NeoForge;
import net.neoforged.neoforge.event.OnDatapackSyncEvent;
import net.neoforged.neoforge.event.server.ServerStartedEvent;
import net.neoforged.neoforge.event.server.ServerStoppedEvent;
import net.neoforged.neoforge.network.PacketDistributor;
import net.neoforged.neoforge.network.event.RegisterPayloadHandlersEvent;
import net.neoforged.neoforge.network.registration.NetworkRegistry;
import net.neoforged.neoforge.network.registration.PayloadRegistrar;
import org.slf4j.Logger;

/** Server-only feed for the Horizon client; the protocol is docs/horizon-sync-protocol.md. */
@Mod(SyncPayloads.MOD_ID)
public final class HorizonSync {
    private static final Logger LOG = LogUtils.getLogger();
    private static final int PROTOCOL = 1;
    private static final String MOD_VERSION = "1.0.0";
    private static final int MAX_PART_BYTES = 256 * 1024;

    private int revision;
    private Snapshot snapshot;

    public HorizonSync(IEventBus modBus) {
        modBus.addListener(this::registerPayloads);
        NeoForge.EVENT_BUS.addListener(this::serverStarted);
        NeoForge.EVENT_BUS.addListener(this::serverStopped);
        NeoForge.EVENT_BUS.addListener(this::datapackSync);
    }

    private void registerPayloads(RegisterPayloadHandlersEvent event) {
        PayloadRegistrar registrar = event.registrar("1").optional();
        // The client side only receives; the Horizon client reads the bytes itself.
        registrar.playToClient(SyncPayloads.Hello.TYPE, SyncPayloads.Hello.CODEC, (payload, context) -> {});
        registrar.playToClient(SyncPayloads.Begin.TYPE, SyncPayloads.Begin.CODEC, (payload, context) -> {});
        registrar.playToClient(SyncPayloads.Part.TYPE, SyncPayloads.Part.CODEC, (payload, context) -> {});
        registrar.playToClient(SyncPayloads.End.TYPE, SyncPayloads.End.CODEC, (payload, context) -> {});
    }

    private void serverStarted(ServerStartedEvent event) {
        rebuild(event.getServer());
    }

    private void serverStopped(ServerStoppedEvent event) {
        snapshot = null;
    }

    private void datapackSync(OnDatapackSyncEvent event) {
        MinecraftServer server = event.getPlayerList().getServer();
        // A reload (no player) rebuilds; a join only resends the cache.
        if (event.getPlayer() == null || snapshot == null) rebuild(server);
        Snapshot current = snapshot;
        if (current == null) return;
        event.getRelevantPlayers().forEach(player -> send(player, current));
    }

    private void rebuild(MinecraftServer server) {
        long began = System.nanoTime();
        int next = revision + 1;
        try {
            BlobBuilder builder = new BlobBuilder(server);
            List<CustomPacketPayload> payloads = new ArrayList<>();
            payloads.add(new SyncPayloads.Hello(PROTOCOL, MOD_VERSION, next));
            addBlob(payloads, next, BlobBuilder.KIND_RECIPES, builder.recipes());
            addBlob(payloads, next, BlobBuilder.KIND_ORDERS, builder.orders());
            addBlob(payloads, next, BlobBuilder.KIND_ITEMS, builder.items());
            snapshot = new Snapshot(next, List.copyOf(payloads));
            revision = next;
            LOG.info("horizon_sync: revision {} built in {} ms", next, (System.nanoTime() - began) / 1_000_000);
        } catch (RuntimeException | LinkageError e) {
            LOG.error("horizon_sync: build failed, keeping the previous revision", e);
        }
    }

    private static void addBlob(List<CustomPacketPayload> payloads, int revision, int kind, byte[] blob) {
        int parts = Math.max(1, (blob.length + MAX_PART_BYTES - 1) / MAX_PART_BYTES);
        payloads.add(new SyncPayloads.Begin(revision, kind, blob.length, parts));
        for (int i = 0; i < parts; i++) {
            int from = i * MAX_PART_BYTES;
            int to = Math.min(blob.length, from + MAX_PART_BYTES);
            payloads.add(new SyncPayloads.Part(revision, kind, i, Arrays.copyOfRange(blob, from, to)));
        }
        payloads.add(new SyncPayloads.End(revision, kind, sha256(blob)));
    }

    private static byte[] sha256(byte[] data) {
        try {
            return MessageDigest.getInstance("SHA-256").digest(data);
        } catch (NoSuchAlgorithmException e) {
            throw new IllegalStateException("SHA-256 is part of every JRE", e);
        }
    }

    private static void send(ServerPlayer player, Snapshot snapshot) {
        for (CustomPacketPayload payload : snapshot.payloads()) {
            if (NetworkRegistry.hasChannel(player.connection, payload.type().id())) {
                PacketDistributor.sendToPlayer(player, payload);
            }
        }
    }
}
