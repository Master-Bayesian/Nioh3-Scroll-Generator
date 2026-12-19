
#ifndef SRC_NIOH3_SHARED_H_
#define SRC_NIOH3_SHARED_H_

#define RENODX_TONE_MAP_TYPE                 0.f
#define RENODX_PEAK_NITS                     100.f
#define RENODX_GAME_NITS                     100.f
#define RENODX_UI_NITS                       100.f
#define RENODX_TONE_MAP_EXPOSURE             shader_injection.colorGradeExposure
#define RENODX_TONE_MAP_GAMMA                shader_injection.tone_map_gamma
#define RENODX_TONE_MAP_HIGHLIGHTS           shader_injection.colorGradeHighlights
#define RENODX_TONE_MAP_SHADOWS              shader_injection.colorGradeShadows
#define RENODX_TONE_MAP_CONTRAST             shader_injection.colorGradeContrast
#define RENODX_TONE_MAP_SATURATION           shader_injection.colorGradeSaturation
#define RENODX_TONE_MAP_HIGHLIGHT_SATURATION shader_injection.colorGradeHighlightSaturation
// #define RENODX_TONE_MAP_BLOWOUT              shader_injection.colorGradeBlowout
#define RENODX_TONE_MAP_FLARE                shader_injection.colorGradeFlare
#define RENODX_RENO_DRT_TONE_MAP_METHOD      renodx::tonemap::renodrt::config::tone_map_method::HERMITE_SPLINE
#define RENODX_RENO_DRT_WHITE_CLIP           65.f  // Cause they're using arri
#define RENODX_SWAP_CHAIN_CUSTOM_COLOR_SPACE 0.f
#define RENODX_SWAP_CHAIN_OUTPUT_PRESET      renodx::draw::SWAP_CHAIN_OUTPUT_PRESET_SDR
//  Game's UI and render are linear, so we gamma correct everything at the end
#define RENODX_GAMMA_CORRECTION            0.f
#define RENODX_INTERMEDIATE_ENCODING       GAMMA_CORRECTION_NONE
#define RENODX_SWAP_CHAIN_GAMMA_CORRECTION 0.f
// Etc effects
#define CUSTOM_FILM_GRAIN_TYPE     NiohEnabled(NIOH_GRAIN)
#define CUSTOM_FILM_GRAIN_STRENGTH shader_injection.custom_film_grain
#define CUSTOM_LUT_STRENGTH        1.f
#define CUSTOM_LUT_SCALING         1.f
#define CUSTOM_RANDOM              shader_injection.custom_random
#define CUSTOM_SHARPNESS           shader_injection.custom_sharpness
#define CUSTOM_VIGNETTE            shader_injection.custom_vignette
#define CUSTOM_DECHROMA              shader_injection.colorGradeBlowout
#define CUSTOM_RED_SUPPRESS          shader_injection.red_suppress
#define CUSTOM_SCENE_LUT_STRENGTH    shader_injection.scene_lut
#define CUSTOM_DRAMATIC_LUT_STRENGTH shader_injection.dramatic_lut
#define FX_BLOOM_STRENGTH            shader_injection.fx_bloom_strength

// RenoDX packed_values stores these bits in one float, without conversion.
#define NIOH_LUT    1u
#define NIOH_TOE    2u
#define NIOH_GRADE  4u
#define NIOH_CHROMA 8u
#define NIOH_BLOOM  16u
#define NIOH_POST   32u
#define NIOH_AGX           64u
#define NIOH_GRAIN         128u
#define NIOH_EMISSIVE_MASK 768u   // bits 8..9: 0=Off, 1=0.8, 2=1.4, 3=2.5
#define NIOH_TONEMAP_MASK  7168u  // bits 10..12: 0=NeuTwo, 1=AgX, 2=ACES, 3=GT, 4=Khronos, 5=Uncharted2
struct ShaderInjectData {
  float flags;
  float scene_lut;
  float dramatic_lut;
  float shadow_ev;

  float purple_suppress;

  float colorGradeExposure;
  float tone_map_gamma;
  float colorGradeHighlights;
  float colorGradeShadows;
  float colorGradeContrast;

  float colorGradeSaturation;
  float colorGradeHighlightSaturation;
  float colorGradeBlowout;
  float colorGradeFlare;

  float bloom_limit;
  float lens_strength;
  float red_suppress;
  float custom_film_grain;

  float custom_random;
  float custom_sharpness;
  float custom_vignette;

  float fx_bloom_strength;
};

#ifndef __cplusplus
#if ((__SHADER_TARGET_MAJOR == 5 && __SHADER_TARGET_MINOR >= 1) || __SHADER_TARGET_MAJOR >= 6)
cbuffer injectedBuffer : register(b13, space50) {
#elif (__SHADER_TARGET_MAJOR < 5) || ((__SHADER_TARGET_MAJOR == 5) && (__SHADER_TARGET_MINOR < 1))
cbuffer injectedBuffer : register(b13) {
#endif
  ShaderInjectData shader_injection : packoffset(c0);
}

#if (__SHADER_TARGET_MAJOR >= 6)
#pragma dxc diagnostic ignored "-Wparentheses-equality"
#endif

bool NiohEnabled(uint flag) {
  return (asuint(shader_injection.flags) & flag) != 0u;
}

uint NiohEmissiveMode() {
  return (asuint(shader_injection.flags) & NIOH_EMISSIVE_MASK) >> 8u;
}

uint NiohToneMapMode() {
  uint m = (asuint(shader_injection.flags) & NIOH_TONEMAP_MASK) >> 10u;
  if (m == 0u && NiohEnabled(NIOH_AGX)) return 1u;
  return m;
}

#include "../../shaders/renodx.hlsl"

#endif

#endif  // SRC_NIOH3_SHARED_H_