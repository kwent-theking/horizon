package qa.horizon;

import com.mojang.brigadier.context.CommandContext;
import com.mojang.brigadier.exceptions.CommandSyntaxException;
import net.minecraft.commands.CommandSourceStack;
import net.minecraft.commands.Commands;
import net.minecraft.commands.arguments.coordinates.BlockPosArgument;
import net.minecraft.core.BlockPos;
import net.minecraft.core.Direction;
import net.minecraft.core.registries.BuiltInRegistries;
import net.minecraft.network.chat.Component;
import net.minecraft.server.level.ServerLevel;
import net.minecraft.world.entity.Entity;
import net.minecraft.world.level.block.entity.BlockEntity;
import net.minecraft.world.level.block.state.properties.BlockStateProperties;
import net.neoforged.fml.common.Mod;
import net.neoforged.neoforge.common.NeoForge;
import net.neoforged.neoforge.event.RegisterCommandsEvent;
import org.joml.Quaternionf;
import org.joml.Vector3f;
import java.util.StringJoiner;

@Mod("horizon_gyro_oracle")
public final class GyroOracle {
    public GyroOracle() {
        NeoForge.EVENT_BUS.addListener(this::registerCommands);
    }

    private void registerCommands(RegisterCommandsEvent event) {
        event.getDispatcher().register(Commands.literal("horizon_gyro_sample")
            .requires(source -> source.hasPermission(2))
            .then(Commands.argument("pos", BlockPosArgument.blockPos()).executes(GyroOracle::sample)));
        event.getDispatcher().register(Commands.literal("horizon_gyro_source")
            .requires(source -> source.hasPermission(2))
            .then(Commands.argument("pos", BlockPosArgument.blockPos()).executes(context -> {
                CommandSourceStack source = context.getSource();
                BlockPos pos = BlockPosArgument.getLoadedBlockPos(context, "pos");
                source.sendSuccess(() -> Component.literal("HORIZON_GYRO_SOURCE " + sourceBlocks(source.getLevel(), pos)), false);
                return 1;
            })));
    }

    private static String sourceBlocks(ServerLevel level, BlockPos controller) {
        StringJoiner blocks = new StringJoiner(",", "[", "]");
        for (int offset = -2; offset <= 2; ++offset) {
            String id = BuiltInRegistries.BLOCK.getKey(level.getBlockState(controller.offset(offset, 1, 0)).getBlock()).toString();
            blocks.add("\"" + id + "\"");
        }
        return blocks.toString();
    }

    private static int sample(CommandContext<CommandSourceStack> context) throws CommandSyntaxException {
        CommandSourceStack source = context.getSource();
        BlockPos pos = BlockPosArgument.getLoadedBlockPos(context, "pos");
        ServerLevel level = source.getLevel();
        BlockEntity bearing = level.getBlockEntity(pos);
        if (bearing == null || !BuiltInRegistries.BLOCK_ENTITY_TYPE.getKey(bearing.getType()).toString()
                .equals("aeronautics:gyroscopic_propeller_bearing")) {
            source.sendFailure(Component.literal("Expected the stock Aeronautics gyro bearing at " + pos));
            return 0;
        }
        try {
            Object moved = bearing.getClass().getMethod("getMovedContraption").invoke(bearing);
            if (!(moved instanceof Entity rotor) || !rotor.isAlive()) {
                source.sendFailure(Component.literal("The stock gyro has no live assembled rotor"));
                return 0;
            }
            Object value = rotor.getClass().getField("tiltQuat").get(rotor);
            if (!(value instanceof Quaternionf tilt)) {
                source.sendFailure(Component.literal("The stock rotor does not expose a Quaternionf tiltQuat"));
                return 0;
            }
            Direction facing = bearing.getBlockState().getValue(BlockStateProperties.FACING);
            Vector3f normal = new Quaternionf(tilt).transform(new Vector3f(
                facing.getStepX(), facing.getStepY(), facing.getStepZ()));
            float rpm = ((Number) bearing.getClass().getMethod("getSpeed").invoke(bearing)).floatValue();
            Object contraption = rotor.getClass().getMethod("getContraption").invoke(rotor);
            int sails = ((Number) contraption.getClass().getMethod("getSailBlocks").invoke(contraption)).intValue();
            String report = "HORIZON_GYRO_SAMPLE {\"uuid\":\"" + rotor.getUUID()
                + "\",\"entity_id\":" + rotor.getId()
                + ",\"locked\":" + level.hasNeighborSignal(pos)
                + ",\"rpm\":" + rpm
                + ",\"sail_blocks\":" + sails
                + ",\"quat\":[" + tilt.x() + "," + tilt.y() + "," + tilt.z() + "," + tilt.w() + "]"
                + ",\"normal\":[" + normal.x() + "," + normal.y() + "," + normal.z() + "]}";
            source.sendSuccess(() -> Component.literal(report), false);
            return 1;
        } catch (ReflectiveOperationException error) {
            source.sendFailure(Component.literal("The pinned gyro oracle could not read tilting data: " + error));
            return 0;
        }
    }
}
