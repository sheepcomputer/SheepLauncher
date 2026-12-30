import {
  DitheringShapes, DitheringTypes, DotGridShapes, GemSmokeShapes, GlassDistortionShapes,
  GlassGridShapes, GrainGradientShapes, HalftoneCmykTypes, HalftoneDotsGrids,
  HalftoneDotsTypes, LiquidMetalShapes, PulsingBorderAspectRatios, ShaderFitOptions,
  WarpPatterns,
} from "@paper-design/shaders";
export const choices = {
  fit: ShaderFitOptions, distortionShape: GlassDistortionShapes,
  "dithering.shape": DitheringShapes, "dithering.type": DitheringTypes,
  "dotGrid.shape": DotGridShapes, "gemSmoke.shape": GemSmokeShapes,
  "flutedGlass.shape": GlassGridShapes, "grainGradient.shape": GrainGradientShapes,
  "halftoneCmyk.type": HalftoneCmykTypes, "halftoneDots.type": HalftoneDotsTypes,
  "halftoneDots.grid": HalftoneDotsGrids, "imageDithering.type": DitheringTypes,
  "liquidMetal.shape": LiquidMetalShapes, "pulsingBorder.aspectRatio": PulsingBorderAspectRatios,
  "warp.shape": WarpPatterns,
};
