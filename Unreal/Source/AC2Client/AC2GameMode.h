#pragma once
#include "AC2Effects.h"
#include "AC2Audio.h"
#include "AC2CharacterData.h"
#include "AC2FarTerrain.h"
#include "AC2Mob.h"
#include "AC2Sky.h"
#include "AC2WorldStream.h"
#include "AC2Network.h"
#include "AC2ScenePresentation.h"
#include "CoreMinimal.h"
#include "GameFramework/GameModeBase.h"
#include "GameFramework/HUD.h"
#include "GameFramework/PlayerController.h"
#include "AC2KeyBindings.h"
#include "AC2GameMode.generated.h"

UCLASS(Config = Engine)
class AAC2GameMode : public AGameModeBase
{
    GENERATED_BODY()
    friend class FAC2VR;
    friend class FAC2TumerokPassageTest;
    friend class FAC2HeldRunningTest;
  public:
    AAC2GameMode();
    virtual void InitGame(const FString& MapName,const FString& Options,FString& ErrorMessage) override;
    virtual void BeginPlay() override;
    virtual void Tick(float DeltaTime) override;
    virtual void EndPlay(const EEndPlayReason::Type Reason) override;
    virtual void RestartPlayer(AController *NewPlayer) override;
    bool LoadBlock(uint32 Block);
    bool TravelToMap(FVector2D Land);
    void ToggleFlight();
    void SetHour(float Hour);
    void LoadCell(uint32 Id);
    void Weather(int32 Index);
    void Rain(float Amount)
    {
        if (Sky)
            Sky->RainOverride = FMath::Clamp(Amount, -1.f, 1.f);
    }
    void SpawnMob(uint32 Visual = 0);
    void TargetNext();
    void Attack();
    bool InCombat() const;
    void SetCombat(bool Enabled);
    void CastBurst(uint32 Id = 0x39000003);
    bool bMap = false, bIndoors = false;
    uint32 PreviewEffect = 0x39000003;
    bool GroundDecal(const FAC2Decal& Data,const FTransform& Frame,AActor* SourceActor)
    {return Effects && Effects->GroundDecal(Data,Frame,SourceActor);}
    bool DamageBlood(AActor* SourceActor) {return SourceActor&&Effects&&Effects->Blood(SourceActor->GetActorTransform(),SourceActor);}
    int32 GroundDecalCount() const {return Effects?Effects->DecalCount():0;}
    float MapHour() const { return Sky ? Sky->Hour() : 12.f; }
    void UIAction(FName Action);
    bool PlaceCharacter();
    bool InWorld() const { return !FrontEnd; }
    bool WantsPortalSpace() const
    {
        return SmokeAvatarEntering || NetworkTravel || bTeleport || PendingCell || bRevealing ||
               (Network && (Network->Phase == TEXT("entering") || Network->NeedsPlacement ||
                            Network->PortalSpaceRequested || (WaitingForExitAnimation && Network->PlayingStoryScene())));
    }
    bool CellVisible(uint32 Cell) const { return Stream && Stream->CellVisible(Cell); }
    uint32 SoundTerrain(const FVector& Position) const {return Stream?Stream->SoundTerrain(Position):0;}
    uint32 MotionTerrain(const FVector& Feet, bool OnLandscape, uint32 ObjectCell=0) const
    {
        return Stream ? Stream->MotionTerrain(Feet,OnLandscape,ObjectCell) : 0x80000001;
    }
    bool InteriorFloorAt(uint32 Cell,const FVector& Position,double MaxDistance,double& Height) const
    {return Stream && Stream->InteriorFloorAt(Cell,Position,MaxDistance,Height);}
    bool WaterAt(const FVector& Position,double& Height) const {return Stream && Stream->WaterAt(Position,Height);}
    bool EnvironmentStats(uint32 Block, FAC2AssetStats& Stats) const { return Stream && Stream->BlockStats(Block,Stats); }
    FAC2PreviewLighting ParticleLightingAt(const FVector& Position) const;
    bool OpenWorld();
    void LeaveWorld();
    void ShowLogin(const FString& Message=FString());
    void SignOut();
    void Connect(const FAC2ConnectionSettings& Settings);
    // In-memory form defaults only. Never retain a password or login ticket here.
    FAC2ConnectionSettings LastLogin;
    FString LastAccountEndpoint;
    bool HasLastLogin=false;
    void Recall();
    TUniquePtr<FAC2Network> Network;
    FAC2CharacterCatalog CharacterCatalog;
    FAC2CharacterStore Characters;
    FString CharacterError;
    bool CharacterDataReady = false;
    float StrikeCooldown() const
    {
        return FMath::Clamp(AttackCooldown / .5f, 0.f, 1.f);
    }
    FString Notice;
    UPROPERTY() TObjectPtr<AAC2Mob> Target;
    const TArray<TWeakObjectPtr<AAC2Mob>> &MobList() const
    {
        return Mobs;
    }
    FString Status;
    UPROPERTY(Config) FString DatDirectory;
    UPROPERTY(Config) FString StartBlock;
    UPROPERTY(Config) int32 ViewRadius = 2;

  private:
#if WITH_DEV_AUTOMATION_TESTS
    friend class FAC2PortalArrivalTest;
    friend class FAC2LiveExaminationTest;
    friend class FAC2ItemShortcutsTest;
    friend class FAC2TextShortcutsTest;
    friend class FAC2AliasesTest;
    friend class FAC2ShortcutSyncTest;
    friend class FAC2GameOptionsSyncTest;
    friend class FAC2AutoTargetTest;
    friend class FAC2SkillEquipmentTest;
    friend class FAC2RecipeShortcutsTest;
    friend class FAC2ConcurrentWindowsTest;
    friend class FAC2ShortcutKeysTest;
    friend class FAC2AnimationContinuityTest;
    friend class FAC2NetworkPresentationTest;
    friend class FAC2StoryMissileRenderTest;
    friend class FAC2GeneralChatTest;
    friend class FAC2FriendsTest;
    friend class FAC2InventoryTransferTest;
    friend class FAC2CombatPickingTest;
#endif
    FAC2ScenePresentationBarrier ArrivalRender;
    bool bRevealing=false;
    bool WaitingForExitAnimation=false;
    void UpdateEnvironment(float Delta);
    bool SceneReadyToReveal();
    TUniquePtr<FAC2Audio> Audio;
    TUniquePtr<FAC2WorldStream> Stream;
    TSharedPtr<class FAC2DisplayGamma, ESPMode::ThreadSafe> DisplayGamma;
    TUniquePtr<FAC2SkyRenderer> Sky;
    TUniquePtr<FAC2FarTerrain> Far;
    TUniquePtr<FAC2Effects> Effects;
    TArray<TWeakObjectPtr<AAC2Mob>> Mobs;
    uint32 PendingCell = 0, InteriorBlock = 0;
    bool bSpawned = false;
    int32 CreatureIndex = 0;
    float EffectSync = 0;
    float AudioEnvironmentSync = 0;
    float AudioGrooveSync = 0;
    float AttackCooldown = 0, RoofTime = 0, InteriorGrace = 0;
    FVector Destination = FVector::ZeroVector, LastSafe = FVector::ZeroVector,
            StreamFocus = FVector::ZeroVector;
    bool bReady = false, bTeleport = false, bWaiting = false, bSmoke = false, bSmokeJumped = false;
    bool FrontEnd=true, LoginStarted=false, SmokeAvatarEntering=false;
    // The 69 room transforms in this copy match Legions 5960 exactly.
    // The 5960 copy is absent from Icefire's cell archive.
    static constexpr uint32 SmokeDungeonCell = 0x0afc0110;
    int32 SmokeStage = 0;
    float SmokeTime = 0, StageTime = 0;
    FVector SmokeStart = FVector::ZeroVector;
    uint32 InitialBlock = 0;
    bool CharacterUIStarted = false, bUISmoke = false;
    bool NetworkTravel = false;
    bool OfflineDeparture = false;
    int32 UIStage = 0;
    float UITime = 0;
    bool StartSmokeAvatar(FString& Error);
    void UISmokeTick(float DeltaTime);
    bool bControllerSmoke=false;
    int32 ControllerStage=0;
    float ControllerTime=0,ControllerNext=2;
    void ControllerSmokeTick(float DeltaTime);
    bool bMapSmoke = false;
    int32 MapStage = 0;
    float MapTime = 0, MapNext = 3;
    void MapSmokeTick(float DeltaTime);
    bool bEnvironmentSmoke = false;
    TUniquePtr<FAC2AssetLibrary> EnvironmentModel;
    TWeakObjectPtr<AActor> EnvironmentCamera, EnvironmentProp;
    void EnvironmentSmokeTick(float DeltaTime);
    void PositionViewer(APlayerController *PC);
    void BeginOfflineTravel();
    bool HasGroundSupport(const class AAC2Explorer* Player, double& Height) const;
    void CompleteTravel(const FVector &Position);
    void SmokeTick(float DeltaTime);
    void FinishSmoke(bool Success, const FString &Message);
};
UCLASS()
class AAC2PlayerController : public APlayerController
{
    GENERATED_BODY()
  public:
    UFUNCTION(Exec) void AC2Block(const FString &HexBlock);
    UFUNCTION(Exec) void AC2Fly();
    UFUNCTION(Exec) void AC2Time(float Hour);
    UFUNCTION(Exec) void AC2Cell(const FString &HexCell);
    UFUNCTION(Exec) void AC2Weather(int32 Index);
    UFUNCTION(Exec) void AC2Rain(float Amount);
    UFUNCTION(Exec) void AC2Effect(const FString &Id);
    UFUNCTION(Exec) void AC2Spawn(const FString &Visual);
    UFUNCTION(Exec) void AC2Recall();
    virtual void SetupInputComponent() override;
    const FAC2KeyBindings& GameplayKeys() const { return Keys; }
    void ApplyGameplayKeys(const FAC2KeyBindings& NewKeys);
    void DispatchPointerKey(FKey Key, const FModifierKeysState& Mods, float Amount = 1);
    bool WalkKeyDown() const;
    void Map();
    void Select();
    void SelectUnderCursor();
    void InspectUnderCursor();
    void UseUnderCursor();
    void Attack();
    void Burst();
    void CombatMode();
    void UseTarget();
    void MissileSkill();
    void Cursor();
    void CloseUI();
    void Chat();
    void Inventory();
    void CharacterStats();
    void CharacterSelect();
    void SetCursor(bool Enabled);
    virtual void FlushPressedKeys() override;
    void RestoreCursor() { SetCursor(true); }
    bool WantsMouseLook() const { return false; }
    // Camera capture lasts only for the held-button gesture.
    bool CameraSteersPlayer=false, MouseForward=false, FreeOrbit=false;
  private:
    FAC2KeyBindings Keys;
    TWeakObjectPtr<UInputComponent> BoundKeyComponent;
    int32 FirstGameplayKey = 0, NumGameplayKeys = 0;
    void DispatchGameplayKey(const FAC2KeyBinding& Binding, bool Pressed, float Amount = 1);
    TOptional<FIntPoint> SavedPointer;
};
UCLASS()
class AAC2HUD : public AHUD
{
    GENERATED_BODY()
  public:
    virtual void DrawHUD() override;
    virtual void Tick(float DeltaSeconds) override;
    TSharedPtr<class FAC2VR> VR;
    void AddSurface(const TSharedRef<SWidget>& Widget, int32 Order);
    void RemoveSurface(const TSharedRef<SWidget>& Widget);
    virtual void BeginPlay() override;
    virtual void EndPlay(const EEndPlayReason::Type Reason) override;
    void InitializeCharacterUI();
    TSharedPtr<class SAC2CharacterUI> CharacterUI;
    TSharedPtr<class SAC2GameUI> GameUI;
    TSharedPtr<class SAC2Cursor> MouseCursor;
    TSharedPtr<class SAC2PortalSpace> PortalUI;
    UPROPERTY() TObjectPtr<class AAC2PortalSpace> PortalEffect;
};
