/*
 * Copyright (C) 2023 Carlos Lopez
 * SPDX-License-Identifier: MIT
 */

#include <include/reshade_api_resource.hpp>
#define ImTextureID ImU64

// #define DEBUG_LEVEL_0  // Reduce log spam
// #define DEBUG_LEVEL_1
// #define DEBUG_LEVEL_2

#include <memory>
#include <embed/shaders.h>

#include <deps/imgui/imgui.h>
#include <include/reshade.hpp>

#include "../../mods/shader.hpp"
#include "../../utils/date.hpp"
#include "../../utils/random.hpp"
#include "../../utils/settings.hpp"
#include "./shared.h"

namespace {

renodx::mods::shader::CustomShaders custom_shaders = {
    // Keep native final_sdr (0xA7517351) untouched to avoid double gamma encoding (washed-out SDR).
    CustomShaderEntry(0xDA09ACE3), CustomShaderEntry(0x6DDCBB4C),
    CustomShaderEntry(0x84BB1EEF), CustomShaderEntry(0x7D8A20C5),
    CustomShaderEntry(0xD2B8CD28),
};

ShaderInjectData shader_injection;
static_assert(sizeof(ShaderInjectData) == 22 * sizeof(float));

using renodx::utils::settings::Setting;
using renodx::utils::settings::Settings;
using renodx::utils::settings::SettingStyle;
using renodx::utils::settings::SettingValueType;

bool Enabled(uint32_t mask) {
  return (std::bit_cast<uint32_t>(shader_injection.flags) & mask) != 0;
}

Setting* Switch(const char* key, const char* label, const char* section, uint32_t flag, const char* tooltip) {
  return new Setting{
      .key = key,
      .binding = &shader_injection.flags,
      .value_type = SettingValueType::BOOLEAN,
      .default_value = 0.f,
      .packed_values = {0u, flag},
      .label = label,
      .section = section,
      .tooltip = tooltip,
      .style = SettingStyle::SEGMENTED,
  };
}

Settings settings = {
    Switch("SDR_EnableLUT", "Enable LUT Control", "Scene LUT", NIOH_LUT,
           "【LUT 滤镜接管开关】开启后可削弱游戏自带的重口味主滤镜与常暗/血池特效滤镜；关闭则 100% 走原版 LUT。"),
    new Setting{
        .key = "SDR_SceneLutStrength",
        .binding = &shader_injection.scene_lut,
        .default_value = 75.f,
        .label = "Scene LUT Strength",
        .section = "Scene LUT",
        .tooltip = "【主场景 LUT 强度 (0-100)】往左拉可从源头消除原版过高的对比度、死黑和偏色，画面越接近干净自然色调（推荐 50-75）。",
        .max = 100.f,
        .is_enabled = [] { return Enabled(NIOH_LUT); },
        .parse = [](float value) { return value * 0.01f; },
    },
    new Setting{
        .key = "SDR_DramaticLutStrength",
        .binding = &shader_injection.dramatic_lut,
        .default_value = 50.f,
        .label = "Dramatic LUT Strength",
        .section = "Scene LUT",
        .tooltip = "【妖界/血池特效 LUT 强度 (0-100)】专门控制常暗、血池、Boss 战的重度滤镜。往左拉可大幅减弱全屏泼红/泼紫油漆感（推荐 40-60）。",
        .max = 100.f,
        .is_enabled = [] { return Enabled(NIOH_LUT); },
        .parse = [](float value) { return value * 0.01f; },
    },
    new Setting{
        .key = "SDR_NeutralMode",
        .binding = &shader_injection.flags,
        .value_type = SettingValueType::INTEGER,
        .default_value = 0.f,
        .packed_values = {0u, 1024u, 2048u, 3072u, 4096u, 5120u},
        .label = "Neutral Base",
        .section = "Scene LUT",
        .tooltip = "【中性底图色调映射 (6 套工业标准曲线)】削弱游戏 LUT 时混合的干净底图：\n• Neutral (NeuTwo)：自然通透、色彩还原准\n• AgX：Blender 电影科学，高光柔和滚降不偏色\n• ACES Filmic：电影/虚幻 3A 标准，立体厚重\n• Gran Turismo：索尼 GT 论文曲线，暗部与高光极稳\n• Khronos PBR：官方写实材质标准，零色偏\n• Uncharted 2：经典动作游戏胶片曲线，对比柔和。",
        .labels = {"NeuTwo", "AgX", "ACES", "Gran Turismo", "Khronos PBR", "Uncharted 2"},
        .is_enabled = [] { return Enabled(NIOH_LUT); },
    },
    Switch("SDR_EnableToe", "Enable Pre-LUT Shadow Protection", "Near Black", NIOH_TOE,
           "【LUT 前近黑保护开关】在进入游戏重口味滤镜前先保住暗部细节，避免洞穴/夜晚被压成死黑；关闭则不做暗部保护。"),
    new Setting{
        .key = "SDR_ShadowEV",
        .binding = &shader_injection.shadow_ev,
        .default_value = 0.4f,
        .label = "Shadow Toe (EV)",
        .section = "Near Black",
        .tooltip = "【近黑细节保护强度 (0.0-1.0 EV)】往右拉可更清晰地看清洞穴/暗处怪物轮廓，同时锁住纯黑不发灰（推荐 0.4-0.6）。",
        .max = 1.0f,
        .format = "%.2f",
        .is_enabled = [] { return Enabled(NIOH_TOE); },
    },
    Switch("SDR_EnableGrade", "Enable SDR Color Grading", "Color Grading", NIOH_GRADE,
           "【SDR 护眼调色总开关】开启后启用下方曝光、Gamma、高光、阴影、饱和度等 9 项调色；关闭则跳过全部调色曲线。"),
    new Setting{
        .key = "SDR_ColorGradeExposure",
        .binding = &shader_injection.colorGradeExposure,
        .default_value = 0.97f,
        .label = "Exposure",
        .section = "Color Grading",
        .tooltip = "【整体曝光度 (LUT 前生效)】往左拉整体变暗，可有效缓解大白天/亮场景刺眼；往右拉整体变亮（默认 1.00，护眼推荐 0.70-0.97）。",
        .max = 2.f,
        .format = "%.2f",
        .is_enabled = [] { return Enabled(NIOH_GRADE); },
    },
    new Setting{
        .key = "SDR_ColorGradeGamma",
        .binding = &shader_injection.tone_map_gamma,
        .default_value = 0.99f,
        .label = "Gamma",
        .section = "Color Grading",
        .tooltip = "【中灰伽马曲线】大于 1.00 让中暗部更沉稳有立体感；小于 1.00 整体更明亮通透（默认 1.00）。",
        .min = 0.75f,
        .max = 1.25f,
        .format = "%.2f",
        .is_enabled = [] { return Enabled(NIOH_GRADE); },
    },
    new Setting{
        .key = "SDR_ColorGradeHighlights",
        .binding = &shader_injection.colorGradeHighlights,
        .default_value = 43.f,
        .label = "Highlights",
        .section = "Color Grading",
        .tooltip = "【高光亮度 (50 为原样)】往左拉压制天空、水面反光、火光过曝，减少刺眼感；往右拉提亮高光（推荐 40-45）。",
        .max = 100.f,
        .is_enabled = [] { return Enabled(NIOH_GRADE); },
        .parse = [](float value) { return value * 0.02f; },
    },
    new Setting{
        .key = "SDR_ColorGradeShadows",
        .binding = &shader_injection.colorGradeShadows,
        .default_value = 56.f,
        .label = "Shadows",
        .section = "Color Grading",
        .tooltip = "【阴影亮度 (50 为原样)】往右拉提亮暗部、往左拉压深暗部。配合上方 Near Black 近黑保护一起微调效果最佳。",
        .max = 100.f,
        .is_enabled = [] { return Enabled(NIOH_GRADE); },
        .parse = [](float value) { return value * 0.02f; },
    },
    new Setting{
        .key = "SDR_ColorGradeContrast",
        .binding = &shader_injection.colorGradeContrast,
        .default_value = 48.f,
        .label = "Contrast",
        .section = "Color Grading",
        .tooltip = "【对比度 (50 为原样)】往左拉柔化原版生硬的明暗反差、让画面更温和护眼；不建议拉高于 50（推荐 45-48）。",
        .max = 100.f,
        .is_enabled = [] { return Enabled(NIOH_GRADE); },
        .parse = [](float value) { return value * 0.02f; },
    },
    new Setting{
        .key = "SDR_ColorGradeSaturation",
        .binding = &shader_injection.colorGradeSaturation,
        .default_value = 46.f,
        .label = "Saturation",
        .section = "Color Grading",
        .tooltip = "【全局饱和度 (50 为原样)】往左拉降低全画面色彩浓度，缓解长时间游玩的视觉疲劳（推荐 42-48）。",
        .max = 100.f,
        .is_enabled = [] { return Enabled(NIOH_GRADE); },
        .parse = [](float value) { return value * 0.02f; },
    },
    new Setting{
        .key = "SDR_ColorGradeHighlightSaturation",
        .binding = &shader_injection.colorGradeHighlightSaturation,
        .default_value = 37.f,
        .label = "Highlight Saturation",
        .section = "Color Grading",
        .tooltip = "【高光饱和度 (50 为原样)】只控制高亮区域（火光、刀光、强反光）的色彩浓淡。往左拉可显著降低亮光刺眼度。",
        .max = 100.f,
        .is_enabled = [] { return Enabled(NIOH_GRADE); },
        .parse = [](float value) { return value * 0.02f; },
    },
    new Setting{
        .key = "SDR_ColorGradeBlowout",
        .binding = &shader_injection.colorGradeBlowout,
        .default_value = 0.f,
        .label = "Blowout",
        .section = "Color Grading",
        .tooltip = "【高光柔和去彩 (0-100)】往右拉后，极亮区域会更自然地向柔和暖白过渡，告别电子荧光漆般的过饱和刺眼感（推荐 20-40）。",
        .max = 100.f,
        .is_enabled = [] { return Enabled(NIOH_GRADE); },
        .parse = [](float value) { return (value * 0.01f); },
    },
    new Setting{
        .key = "SDR_ColorGradeFlare",
        .binding = &shader_injection.colorGradeFlare,
        .default_value = 0.f,
        .label = "Flare",
        .section = "Color Grading",
        .tooltip = "【暗部眩光压实 (0-100)】往右拉可压实极暗部，消除暗处发朦发灰的感觉，让黑位更干净通透。",
        .max = 100.f,
        .is_enabled = [] { return Enabled(NIOH_GRADE); },
        .parse = [](float value) { return value * 0.01f; },
    },
    Switch("SDR_EnableChroma", "Enable Chroma Suppress (Red/Purple)", "Chroma", NIOH_CHROMA,
           "【红/紫荧光色专项压制开关】只针对高纯度刺眼红/紫降饱和，完全不影响岩石、皮肤、盔甲和 UI；关闭则不压制。"),
    new Setting{
        .key = "SDR_RedSuppress",
        .binding = &shader_injection.red_suppress,
        .default_value = 40.f,
        .label = "Red Suppress",
        .section = "Chroma",
        .tooltip = "【高纯度红光压制 (0-100)】专门把血池、红晶、红墙的刺眼荧光红压成沉稳暗红/砖红，不影响其他正常颜色（推荐 20-40）。",
        .max = 100.f,
        .is_enabled = [] { return Enabled(NIOH_CHROMA); },
        .parse = [](float value) { return value * 0.01f; },
    },
    new Setting{
        .key = "SDR_PurpleSuppress",
        .binding = &shader_injection.purple_suppress,
        .default_value = 40.0f,
        .label = "Purple Suppress",
        .section = "Chroma",
        .tooltip = "【高纯度紫光压制 (0-100)】专门柔化常暗、妖气与紫色特效的刺眼荧光紫，不影响其他颜色（推荐 30-50）。",
        .max = 100.0f,
        .format = "%.0f",
        .is_enabled = [] { return Enabled(NIOH_CHROMA); },
        .parse = [](float value) { return value * 0.01f; },
    },
    new Setting{
        .key = "SDR_EmissiveRedProtect",
        .binding = &shader_injection.flags,
        .value_type = SettingValueType::INTEGER,
        .default_value = 2.f,
        .packed_values = {0u, 256u, 512u, 768u},
        .label = "Emissive Red Protect",
        .section = "Chroma",
        .tooltip = "【怪物大招红光保护】利用亮度区分普通血池与高亮红光攻击：\n• Off：不保护，全部红光一起压\n• Strong (0.8)：最强保护，尽量保住所有怪物红光\n• Balanced (1.4)：均衡推荐，压血池同时放行大招红光\n• High Only (2.5)：仅放行极高亮爆发红光。",
        .labels = {"Off", "Strong (0.8)", "Balanced (1.4)", "High Only (2.5)"},
        .style = SettingStyle::SEGMENTED,
        .is_enabled = [] { return Enabled(NIOH_CHROMA); },
    },
    Switch("SDR_EnableBloom", "Enable Bloom & Flare Control", "Bloom and Lens Flare", NIOH_BLOOM,
           "【泛光与镜头光斑控制开关】开启后可单独调节 Bloom 强度、防爆闪峰值上限和镜头光斑；关闭则 100% 走原版泛光。"),
    new Setting{
        .key = "SDR_FxBloomStrength",
        .binding = &shader_injection.fx_bloom_strength,
        .default_value = 35.f,
        .label = "Bloom Strength",
        .section = "Bloom and Lens Flare",
        .tooltip = "【全局泛光强度 (0-100)】往左拉减弱刺眼的画面光晕溢散；设为 0 彻底关闭泛光，设为 10-25 可保留轻微氛围感。",
        .max = 100.f,
        .is_enabled = [] { return Enabled(NIOH_BLOOM); },
        .parse = [](float value) { return value * 0.01f; },
    },
    new Setting{
        .key = "SDR_BloomLimit",
        .binding = &shader_injection.bloom_limit,
        .default_value = 4.0f,
        .label = "Bloom Peak Limit",
        .section = "Bloom and Lens Flare",
        .tooltip = "【泛光峰值软上限 (防战斗爆闪)】数值越小对瞬间技能爆闪的压制越强（推荐 2.0-4.0）；设为 0 表示关闭峰值限制。",
        .max = 64.0f,
        .format = "%.2f",
        .is_enabled = [] { return Enabled(NIOH_BLOOM); },
    },
    new Setting{
        .key = "SDR_LensStrength",
        .binding = &shader_injection.lens_strength,
        .default_value = 70.0f,
        .label = "Lens Flare Strength",
        .section = "Bloom and Lens Flare",
        .tooltip = "【独立镜头光斑强度 (0-100)】单独控制游戏内部的大面积镜头眩光/光斑，往左拉减少强光晃眼。",
        .max = 100.0f,
        .format = "%.0f",
        .is_enabled = [] { return Enabled(NIOH_BLOOM); },
        .parse = [](float value) { return value * 0.01f; },
    },
    Switch("SDR_EnablePost", "Enable Post Effects (Grain / Vignette / RCAS)", "Post Effects", NIOH_POST,
           "【后处理特效开关】开启后可控制胶片颗粒、四周暗角和 RCAS 锐化；关闭则全部还原游戏原版。"),
    new Setting{
        .key = "SDR_fxFilmGrainType",
        .binding = &shader_injection.flags,
        .value_type = SettingValueType::BOOLEAN,
        .default_value = 1.f,
        .packed_values = {0u, NIOH_GRAIN},
        .label = "Film Grain Type",
        .section = "Post Effects",
        .tooltip = "【胶片颗粒模式】Vanilla 为游戏原版颗粒；Perceptual 为更细腻的感知颗粒（配合下方 FilmGrain 设为 0 可彻底去噪点）。",
        .labels = {"Vanilla", "Perceptual"},
        .style = SettingStyle::SEGMENTED,
        .is_enabled = [] { return Enabled(NIOH_POST); },
    },
    new Setting{
        .key = "SDR_FxFilmGrain",
        .binding = &shader_injection.custom_film_grain,
        .default_value = 0.f,
        .label = "FilmGrain",
        .section = "Post Effects",
        .tooltip = "【胶片颗粒强度 (0-100)】设为 0 可彻底关闭画面噪点，让画面更干净清晰。",
        .max = 100.f,
        .is_enabled = [] { return Enabled(NIOH_POST) && Enabled(NIOH_GRAIN); },
        .parse = [](float value) { return value * 0.01f; },
    },
    new Setting{
        .key = "SDR_FxVignette",
        .binding = &CUSTOM_VIGNETTE,
        .default_value = 100.f,
        .label = "Vignette",
        .section = "Post Effects",
        .tooltip = "【屏幕四周暗角强度 (0-100)】100 保留原版暗角；往左拉到 0 可彻底去掉屏幕边缘黑框压抑感。",
        .max = 100.f,
        .is_enabled = [] { return Enabled(NIOH_POST); },
        .parse = [](float value) { return value * 0.01f; },
    },
    new Setting{
        .key = "SDR_FxSharpness",
        .binding = &shader_injection.custom_sharpness,
        .default_value = 20.f,
        .label = "RCAS Sharpness",
        .section = "Post Effects",
        .tooltip = "【RCAS 锐化强度 (0-100)】适度（15-25）可提升贴图清晰度；过高容易引起树叶/铁网高频闪烁伤眼，设为 0 关闭。",
        .max = 100.f,
        .is_enabled = [] { return Enabled(NIOH_POST); },
        .parse = [](float value) { return value == 0 ? 0.f : exp2(-(1.f - (value * 0.01f))); },
    },
    new renodx::utils::settings::Setting{
        .value_type = renodx::utils::settings::SettingValueType::TEXT,
        .label = "Native SDR / BT.709 / Gamma 2.2 - Keep in-game HDR OFF.",
        .section = "Instructions",
    },
    new renodx::utils::settings::Setting{
        .value_type = renodx::utils::settings::SettingValueType::TEXT,
        .label = "Game mod by Ritsu, Maintained by Marat, RenoDX Framework by ShortFuse.",
        .section = "About",
    },
    new renodx::utils::settings::Setting{
        .value_type = renodx::utils::settings::SettingValueType::TEXT,
        .label = std::string("Build: ") + renodx::utils::date::ISO_DATE_TIME,
        .section = "About",
    },

};

void OnPresetOff() {
  for (auto key : {"SDR_EnableLUT", "SDR_EnableToe", "SDR_EnableGrade",
                   "SDR_EnableChroma", "SDR_EnableBloom", "SDR_EnablePost"}) {
    renodx::utils::settings::UpdateSetting(key, 0.f);
  }
}

}  // namespace

extern "C" __declspec(dllexport) constexpr const char* NAME = "RenoDX for Nioh 3 SDR";
extern "C" __declspec(dllexport) constexpr const char* DESCRIPTION = "RenoDX for Nioh 3 SDR";

BOOL APIENTRY DllMain(HMODULE h_module, DWORD fdw_reason, LPVOID lpv_reserved) {
  switch (fdw_reason) {
    case DLL_PROCESS_ATTACH:
      if (!reshade::register_addon(h_module)) return FALSE;

      for (auto& [hash, shader] : custom_shaders) {
        // Bypass replacement entirely for inactive passes, including Preset Off.
        const uint32_t mask = hash == 0xDA09ACE3 ? NIOH_BLOOM
                            : (hash == 0x6DDCBB4C || hash == 0x84BB1EEF) ? NIOH_POST
                            : NIOH_LUT | NIOH_TOE | NIOH_GRADE | NIOH_CHROMA | NIOH_BLOOM | NIOH_POST;
        shader.on_replace = [mask](reshade::api::command_list*) { return Enabled(mask); };
        shader.on_draw = [hash, seen = std::make_shared<std::atomic_bool>(false)](reshade::api::command_list*) {
          if (!seen->exchange(true)) {
            char msg[80];
            std::snprintf(msg, sizeof(msg), "Nioh3 SDR draw 0x%08X", hash);
            reshade::log::message(reshade::log::level::info, msg);
          }
          return true;
        };
      }
      renodx::mods::shader::on_init_pipeline_layout = [](reshade::api::device* device, auto, auto) {
        return device->get_api() == reshade::api::device_api::d3d12;  // So overlays dont kill the game
      };
      renodx::mods::shader::expected_constant_buffer_space = 50;
      renodx::mods::shader::expected_constant_buffer_index = 13;
      renodx::mods::shader::allow_multiple_push_constants = true;
      break;
    case DLL_PROCESS_DETACH:
      reshade::unregister_addon(h_module);
      break;
  }

  renodx::utils::settings::Use(fdw_reason, &settings, &OnPresetOff);

  renodx::mods::shader::Use(fdw_reason, custom_shaders, &shader_injection);
  renodx::utils::random::binds.push_back(&shader_injection.custom_random);
  renodx::utils::random::Use(fdw_reason);
  return TRUE;
}