#pragma once

#include "SceneViewExtension.h"

class FAC2DisplayGamma final : public FWorldSceneViewExtension
{
public:
    using FWorldSceneViewExtension::FWorldSceneViewExtension;

    void SetupViewFamily(FSceneViewFamily&) override {}
    void SetupView(FSceneViewFamily&, FSceneView&) override {}
    void BeginRenderViewFamily(FSceneViewFamily&) override {}
    void SubscribeToPostProcessingPass(EPostProcessingPass Pass, const FSceneView& View,
        FPostProcessingPassDelegateArray& Callbacks, bool Enabled) override;

    bool HasRendered() const { return Rendered.Load(); }

private:
    FScreenPassTexture Apply(FRDGBuilder& Graph, const FSceneView& View, const FPostProcessMaterialInputs& Inputs);
    TAtomic<bool> Rendered{false};
};
