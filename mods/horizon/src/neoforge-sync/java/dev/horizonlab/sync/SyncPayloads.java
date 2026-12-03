package dev.horizonlab.sync;

import net.minecraft.network.FriendlyByteBuf;
import net.minecraft.network.RegistryFriendlyByteBuf;
import net.minecraft.network.codec.StreamCodec;
import net.minecraft.network.protocol.common.custom.CustomPacketPayload;
import net.minecraft.resources.ResourceLocation;

/** The four clientbound payloads of horizon_sync v1. Bodies follow docs/horizon-sync-protocol.md. */
final class SyncPayloads {
    static final String MOD_ID = "horizon_sync";

    private SyncPayloads() {}

    private static <T extends CustomPacketPayload> CustomPacketPayload.Type<T> newType(String name) {
        return new CustomPacketPayload.Type<>(ResourceLocation.fromNamespaceAndPath(MOD_ID, name));
    }

    record Hello(int protocol, String modVersion, int revision) implements CustomPacketPayload {
        static final Type<Hello> TYPE = newType("hello");
        static final StreamCodec<RegistryFriendlyByteBuf, Hello> CODEC =
                StreamCodec.of((buf, v) -> v.write(buf), Hello::read);

        void write(FriendlyByteBuf buf) {
            buf.writeVarInt(protocol);
            buf.writeUtf(modVersion);
            buf.writeVarInt(revision);
        }

        static Hello read(FriendlyByteBuf buf) {
            return new Hello(buf.readVarInt(), buf.readUtf(), buf.readVarInt());
        }

        @Override
        public Type<? extends CustomPacketPayload> type() {
            return TYPE;
        }
    }

    record Begin(int revision, int kind, int totalLength, int partCount) implements CustomPacketPayload {
        static final Type<Begin> TYPE = newType("begin");
        static final StreamCodec<RegistryFriendlyByteBuf, Begin> CODEC =
                StreamCodec.of((buf, v) -> v.write(buf), Begin::read);

        void write(FriendlyByteBuf buf) {
            buf.writeVarInt(revision);
            buf.writeByte(kind);
            buf.writeVarInt(totalLength);
            buf.writeVarInt(partCount);
        }

        static Begin read(FriendlyByteBuf buf) {
            return new Begin(buf.readVarInt(), buf.readUnsignedByte(), buf.readVarInt(), buf.readVarInt());
        }

        @Override
        public Type<? extends CustomPacketPayload> type() {
            return TYPE;
        }
    }

    record Part(int revision, int kind, int index, byte[] data) implements CustomPacketPayload {
        static final Type<Part> TYPE = newType("part");
        static final StreamCodec<RegistryFriendlyByteBuf, Part> CODEC =
                StreamCodec.of((buf, v) -> v.write(buf), Part::read);

        void write(FriendlyByteBuf buf) {
            buf.writeVarInt(revision);
            buf.writeByte(kind);
            buf.writeVarInt(index);
            buf.writeByteArray(data);
        }

        static Part read(FriendlyByteBuf buf) {
            return new Part(buf.readVarInt(), buf.readUnsignedByte(), buf.readVarInt(), buf.readByteArray());
        }

        @Override
        public Type<? extends CustomPacketPayload> type() {
            return TYPE;
        }
    }

    record End(int revision, int kind, byte[] sha256) implements CustomPacketPayload {
        static final Type<End> TYPE = newType("end");
        static final StreamCodec<RegistryFriendlyByteBuf, End> CODEC =
                StreamCodec.of((buf, v) -> v.write(buf), End::read);

        void write(FriendlyByteBuf buf) {
            buf.writeVarInt(revision);
            buf.writeByte(kind);
            buf.writeBytes(sha256);
        }

        static End read(FriendlyByteBuf buf) {
            int rev = buf.readVarInt();
            int kind = buf.readUnsignedByte();
            byte[] hash = new byte[32];
            buf.readBytes(hash);
            return new End(rev, kind, hash);
        }

        @Override
        public Type<? extends CustomPacketPayload> type() {
            return TYPE;
        }
    }
}
