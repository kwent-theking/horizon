package dev.horizonlab.sync;

import java.util.List;
import net.minecraft.network.protocol.common.custom.CustomPacketPayload;

/** One revision of every blob, already cut into payloads in send order (hello first). */
record Snapshot(int revision, List<CustomPacketPayload> payloads) {}
