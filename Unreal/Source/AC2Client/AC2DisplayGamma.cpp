#include "AC2DisplayGamma.h"
#include "GlobalShader.h"
#include "Misc/CommandLine.h"
#include "Misc/Parse.h"
#include "RenderGraphUtils.h"
#include "PostProcess/PostProcessMaterialInputs.h"
#include "RenderGraphBuilder.h"
#include "SceneView.h"
#include "ScreenPass.h"
#include "ShaderParameterStruct.h"
#include "UnrealClient.h"

namespace
{
class FAC2DisplayGammaPS : public FGlobalShader
{
public:
    DECLARE_GLOBAL_SHADER(FAC2DisplayGammaPS);
    SHADER_USE_PARAMETER_STRUCT(FAC2DisplayGammaPS, FGlobalShader);
    BEGIN_SHADER_PARAMETER_STRUCT(FParameters, )
        SHADER_PARAMETER_STRUCT_REF(FViewUniformShaderParameters, View)
        SHADER_PARAMETER_RDG_TEXTURE(Texture2D, LinearScene)
        SHADER_PARAMETER_SAMPLER(SamplerState, LinearSceneSampler)
        SHADER_PARAMETER(float, InverseDisplayGamma)
        RENDER_TARGET_BINDING_SLOTS()
    END_SHADER_PARAMETER_STRUCT()
    static bool ShouldCompilePermutation(const FGlobalShaderPermutationParameters& Parameters)
    {
        return IsFeatureLevelSupported(Parameters.Platform, ERHIFeatureLevel::SM5);
    }
};
IMPLEMENT_GLOBAL_SHADER(FAC2DisplayGammaPS, "/AC2/Private/AC2DisplayGamma.usf", "MainPS", SF_Pixel);

// For the packaged controller regression, put calibrated linear colors into
// the world buffer before the output transform. Screenshots include the actual
// transfer, FXAA, backbuffer quantization and Slate composite.
FScreenPassTexture DrawCalibration(FRDGBuilder& Graph, const FSceneView& View, const FPostProcessMaterialInputs& Inputs)
{
    const auto Scene = FScreenPassTexture::CopyFromSlice(Graph, Inputs.GetInput(EPostProcessMaterialInput::SceneColor));
    constexpr float Levels[] = { 0.f, .003f, .018f, .05f, .18f, .5f, .75f, 1.f };
    const auto Origin = Scene.ViewRect.Min + FIntPoint(Scene.ViewRect.Width() / 2, Scene.ViewRect.Height() * 2 / 3);
    if (Scene.ViewRect.Contains(Origin + FIntPoint(256, 32)))
    {
        for (int32 I = 0; I < UE_ARRAY_COUNT(Levels); ++I)
        {
            const auto Corner = Origin + FIntPoint(I * 32, 0);
            const float Grey = Levels[I]; // Eye adaptation is disabled in the game viewport.
            AddClearRenderTargetPass(Graph, Scene.Texture, FLinearColor(Grey, Grey, Grey, 1),
                FIntRect(Corner, Corner + FIntPoint(32, 32)));
        }
    }
    if (Inputs.OverrideOutput.IsValid())
    {
        AddDrawTexturePass(Graph, View, Scene, Inputs.OverrideOutput);
        return Inputs.OverrideOutput;
    }
    return Scene;
}

}

void FAC2DisplayGamma::SubscribeToPostProcessingPass(EPostProcessingPass Pass, const FSceneView& View,
    FPostProcessingPassDelegateArray& Callbacks, bool Enabled)
{
    // Development can select UE's own gamma-only permutation. Shipping locks its
    // tonemapper on, so replace that pass while leaving translucency and FXAA in place.
    if (View.bIsSceneCapture || View.bIsReflectionCapture || View.bIsPlanarReflection) return;
    static const bool Calibrate = FParse::Param(FCommandLine::Get(), TEXT("AC2GammaCalibration")) &&
        FParse::Param(FCommandLine::Get(), TEXT("AC2ControllerSmoke"));
    if (Calibrate && Pass == EPostProcessingPass::MotionBlur)
        Callbacks.Add(FPostProcessingPassDelegate::CreateStatic(&DrawCalibration));
    if (Pass == EPostProcessingPass::ReplacingTonemapper && Enabled && View.Family->EngineShowFlags.Tonemapper)
        Callbacks.Add(FPostProcessingPassDelegate::CreateRaw(this, &FAC2DisplayGamma::Apply));
}

FScreenPassTexture FAC2DisplayGamma::Apply(FRDGBuilder& Graph, const FSceneView& View,
    const FPostProcessMaterialInputs& Inputs)
{
    const auto Scene = FScreenPassTexture::CopyFromSlice(Graph, Inputs.GetInput(EPostProcessMaterialInput::SceneColor));
    FScreenPassRenderTarget Output = Inputs.OverrideOutput;
    if (!Output.IsValid())
    {
        const auto& Backbuffer = View.Family->RenderTarget->GetRenderTargetTexture();
        const EPixelFormat Format = Backbuffer.IsValid() ? Backbuffer->GetFormat() : PF_FloatRGBA;
        const auto Desc = FRDGTextureDesc::Create2D(Scene.Texture->Desc.Extent, Format, FClearValueBinding::None,
            TexCreate_RenderTargetable | TexCreate_ShaderResource);
        Output = FScreenPassRenderTarget(Graph.CreateTexture(Desc, TEXT("AC2.DisplayGamma")), Scene.ViewRect,
            ERenderTargetLoadAction::ENoAction);
    }
    auto* Params = Graph.AllocParameters<FAC2DisplayGammaPS::FParameters>();
    Params->View = View.ViewUniformBuffer;
    Params->LinearScene = Scene.Texture;
    Params->LinearSceneSampler = TStaticSamplerState<SF_Point>::GetRHI();
    Params->InverseDisplayGamma = 1.f / View.Family->RenderTarget->GetDisplayGamma();
    Params->RenderTargets[0] = Output.GetRenderTargetBinding();
    const TShaderMapRef<FAC2DisplayGammaPS> Shader(GetGlobalShaderMap(View.GetFeatureLevel()));
    AddDrawScreenPass(Graph, RDG_EVENT_NAME("AC2 Display Gamma"), View, FScreenPassTextureViewport(Output),
        FScreenPassTextureViewport(Scene), Shader, Params);
    Rendered.Store(true);
    return Output;
}
