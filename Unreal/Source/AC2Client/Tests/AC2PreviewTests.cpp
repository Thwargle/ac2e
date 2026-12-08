#include "AC2Assets.h"
#include "AC2CharacterData.h"
#include "AC2Portrait.h"
#include "Components/SceneCaptureComponent2D.h"
#include "Engine/Engine.h"
#include "Engine/World.h"
#include "Engine/TextureRenderTarget2D.h"
#include "Misc/AutomationTest.h"
#include "Materials/MaterialInstanceDynamic.h"
#include "ProceduralMeshComponent.h"

#if WITH_DEV_AUTOMATION_TESTS
IMPLEMENT_SIMPLE_AUTOMATION_TEST(FAC2PreviewLightingTest, "AC2.Data.NativePreviewLightingAndAppearance",
    EAutomationTestFlags::EditorContext | EAutomationTestFlags::EngineFilter)
bool FAC2PreviewLightingTest::RunTest(const FString&)
{
    const FString Directory = AC2::ResolveDatDirectory(TEXT(""));
    const auto Init = UWorld::InitializationValues().AllowAudioPlayback(false).RequiresHitProxies(false)
        .CreateNavigation(false).CreateAISystem(false).ShouldSimulatePhysics(false).CreateFXSystem(false);
    UWorld* World = UWorld::CreateWorld(EWorldType::Game, false, NAME_None, nullptr, true, ERHIFeatureLevel::Num, &Init);
    GEngine->CreateNewWorldContext(EWorldType::Game).SetCurrentWorld(World);
    auto* Portrait = World->SpawnActor<AAC2Portrait>();
    TestFalse(TEXT("Native RGB is not tone mapped"), Portrait->Capture->ShowFlags.Tonemapper);
    TestFalse(TEXT("Exposure cannot change between preview screens"), Portrait->Capture->ShowFlags.EyeAdaptation);
    FString Error;
    {
        FAC2AssetLibrary SceneAssets;
        SceneAssets.SetPreviewLighting({}, FTransform::Identity);
        FAC2UISceneInfo Selection, Lineup, Human;
        if (TestTrue(TEXT("Open preview DATs"), SceneAssets.Open(Directory, Error)))
        {
            TestTrue(TEXT("Selection scene decoded"), SceneAssets.DrawUIScene(0x21000001, Portrait, Portrait->Stage, &Selection));
            TestEqual(TEXT("No-light selection uses native default sun"), Selection.Lighting.Lights.Num(), 1);
            if (!Selection.Lighting.Lights.IsEmpty())
                TestTrue(TEXT("Selection default light direction"), Selection.Lighting.Lights[0].Directional &&
                    Selection.Lighting.Lights[0].Direction.Equals(FVector(.3, -.9, -1).GetSafeNormal()));
            const int32 PriorSources=SceneAssets.ParticleSources().Num();
            TestTrue(TEXT("Lineup scene decoded"), SceneAssets.DrawUIScene(0x2100000b, Portrait, Portrait->Stage, &Lineup));
            // Visual 1F0003C6 selects table 20000054/key 81000001/value 1:
            // its four startup entries resolve to the blue particle family,
            // rather than the default fire in static FX table 1E00003A.
            TMap<uint32,int32> LineupDescriptors;
            for(int32 I=PriorSources;I<SceneAssets.ParticleSources().Num();++I)
                ++LineupDescriptors.FindOrAdd(SceneAssets.ParticleSources()[I].Descriptor);
            for(uint32 Id=0x39000136;Id<=0x39000139;++Id)
                TestEqual(FString::Printf(TEXT("Both braziers use authored blue layer %08X"),Id),LineupDescriptors.FindRef(Id),2);
            for(uint32 Id=0x39000126;Id<=0x39000129;++Id)
                TestFalse(TEXT("Default fire does not leak through appearance override"),LineupDescriptors.Contains(Id));
            TestEqual(TEXT("Three authored lineup lights"), Lineup.Lighting.Lights.Num(), 3);
            if (Lineup.Lighting.Lights.Num() == 3)
            {
                const auto& Key = Lineup.Lighting.Lights[2];
                TestTrue(TEXT("Native key light position, range and intensity"), Key.Position.Equals(FVector(209,321,259), .01) &&
                    FMath::IsNearlyEqual(Key.Range,3000.f) && FMath::IsNearlyEqual(Key.Intensity,1.25f));
                TestTrue(TEXT("Native packed color is not gamma-decoded"), Key.Diffuse.Equals(FColor(0xffffbd63).ReinterpretAsLinear()));
            }
            TestTrue(TEXT("Human scene decoded"), SceneAssets.DrawUIScene(0x21000007, Portrait, Portrait->Stage, &Human));
            TestEqual(TEXT("All four human lights retained"), Human.Lighting.Lights.Num(), 4);
            Human.Lighting.FollowCamera(FVector(0,-1,0));
            const auto* Camera = Human.Lighting.Lights.FindByPredicate([](const auto& L){ return L.Name == TEXT("Light_1"); });
            TestTrue(TEXT("Creator applies the native downward camera light"), Camera && Camera->Directional &&
                Camera->Direction.Equals(FVector(0,-1,-.5).GetSafeNormal()));
            TestTrue(TEXT("Native camera ambient"), FMath::IsNearlyEqual(Human.Lighting.Ambient.R,.2f));
        }
    }
    FAC2CharacterCatalog Catalog;
    if (TestTrue(TEXT("Creation matrix and body visuals loaded"), Catalog.Open(Directory,Error)))
    {
        for (int32 I=0; I<Catalog.Avatars.Num(); ++I)
        {
            const auto& A = Catalog.Avatars[I];
            TArray<FLinearColor> DefaultTints;
            TArray<UTexture*> DefaultSkinTextures;
            for (bool Last : {false,true})
            {
                auto Choices = A.Defaults();
                if (Last) for (auto& C : Choices) C.Value = A.Choices[C.Key].Num()-1;
                auto Creation = A.Resolve(Choices);
                auto Login = Creation;
                // The server must retain explicit zero traits. Native hashes
                // arrive in a different order, which must not change the colors.
                Login.Sort([](const auto& L,const auto& R){return L.Table==R.Table ? L.Key<R.Key : L.Table<R.Table;});
                auto* First = World->SpawnActor<AAC2Portrait>();
                auto* Second = World->SpawnActor<AAC2Portrait>();
                FAC2AssetLibrary Creator, LoggedIn;
                if (TestTrue(TEXT("Both preview appearances load"), Creator.Open(Directory,Error) && LoggedIn.Open(Directory,Error) &&
                    Creator.DrawModel(A.Physics,First,First->Body,Creation) && LoggedIn.DrawModel(A.BodyVisual,Second,Second->Body,Login)))
                    TestEqual(FString::Printf(TEXT("Avatar %d %s colors survive native login"),I,Last?TEXT("last"):TEXT("default")),
                        LoggedIn.AppearanceFingerprint(),Creator.AppearanceFingerprint());
                TArray<FLinearColor> Tints;
                TArray<UTexture*> SkinTextures;
                TInlineComponentArray<UProceduralMeshComponent*> Meshes(First);
                for(auto* Mesh:Meshes)for(int32 Slot=0;Slot<Mesh->GetNumMaterials();++Slot)
                    if(auto* M=Cast<UMaterialInstanceDynamic>(Mesh->GetMaterial(Slot))){
                        Tints.Add(M->K2_GetVectorParameterValue(TEXT("Tint")));
                        if (A.Race == 8)
                        {
                            // Drudge skin replaces the base texture. Both models share DAT texture resources.
                            SkinTextures.Add(M->K2_GetTextureParameterValue(TEXT("Albedo")));
                            SkinTextures.Add(M->K2_GetTextureParameterValue(TEXT("AC2Stage0Texture")));
                        }
                        if(M->K2_GetVectorParameterValue(TEXT("AC2Stage1Color")).R==8){
                            TestNotNull(TEXT("Native signed detail sampler has its DAT default"),M->K2_GetTextureParameterValue(TEXT("AC2Stage1Texture")));
                            TestTrue(TEXT("Palette stage is reached after detail texture"),M->K2_GetVectorParameterValue(TEXT("AC2Stage2Color")).R>1);
                        }
                    }
                if (!Last && A.Race==1 && A.Sex==4096)
                {
                    auto Skin=A.Choices[4].Last();
                    auto Variant=[&](uint32 Group){
                        FAC2AssetLibrary Model; auto* Actor=World->SpawnActor<AAC2Portrait>();
                        Skin.PartGroup=Group;
                        auto Appearance=Creation; Appearance.Add(Skin);
                        TestTrue(TEXT("Scoped skin variant loads"),Model.Open(Directory,Error) && Model.DrawModel(A.Physics,Actor,Actor->Body,Appearance));
                        const uint32 Hash=Model.AppearanceFingerprint();Actor->Destroy();return Hash;};
                    const uint32 Base=Creator.AppearanceFingerprint();
                    TestEqual(TEXT("An absent part cannot recolor any character mesh"),Variant(0xcafebeef),Base);
                    TestNotEqual(TEXT("A global skin change reaches the character"),Variant(0),Base);
                    TestNotEqual(TEXT("An override for the native body group reaches its meshes"),Variant(0x81000001),Base);
                }
                if (!Last)
                {
                    DefaultTints = MoveTemp(Tints);
                    DefaultSkinTextures = MoveTemp(SkinTextures);
                }
                else if (A.Race == 8)
                    TestTrue(TEXT("Drudge skin swaps the renderer’s bound texture"), SkinTextures != DefaultSkinTextures);
                else
                    TestTrue(FString::Printf(TEXT("Avatar %d sliders change rendered material colors"), I), Tints != DefaultTints);
                First->Destroy(); Second->Destroy();
            }
        }
    }
    TestTrue(TEXT("Selection render target created"),Portrait->ShowSelection(Directory,{{0x1f000023,1,1,{}}},0,5));
    if(Portrait->Image)
    {
        TestEqual(TEXT("Native previews use linear HDR with inverse opacity"),Portrait->Image->GetFormat(),PF_FloatRGBA);
        TestTrue(TEXT("Scene capture keeps linear RGB for the UI compositor"),Portrait->Image->bForceLinearGamma);
        TestEqual(TEXT("Scene capture does not apply display gamma twice"),Portrait->Image->TargetGamma,1.f);
        TestTrue(TEXT("Capture compositor retains additive pixels with premultiplied alpha"),
            Portrait->Composite && Portrait->Composite->GetBlendMode()==BLEND_AlphaComposite);
    }
    auto* Torch=World->SpawnActor<AAC2Portrait>();
    TestTrue(TEXT("Native torch scene loads"),Torch->ShowScene(Directory,0x21000009,FIntPoint(396,303)));
    FAC2AssetLibrary TorchAssets;FAC2UISceneInfo TorchInfo;
    if(TorchAssets.Open(Directory,Error) && TorchAssets.DrawUIScene(0x21000009,Torch,Torch->Stage,&TorchInfo)){
        TestTrue(TEXT("Native torch camera is orthographic"),TorchInfo.Orthographic);
        TestTrue(TEXT("Vertical camera scale converted to horizontal UE width"),
            FMath::IsNearlyEqual(Torch->Capture->OrthoWidth,TorchInfo.OrthoHeight*396/303));
    }else AddError(TEXT("Torch scene camera unavailable"));
    World->DestroyWorld(false); GEngine->DestroyWorldContext(World);
    return true;
}
#endif
