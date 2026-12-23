#if WITH_EDITOR
#include "AC2VR.h"
#include "AC2VRPanel.h"
#include "AC2GameMode.h"
#include "AC2GameUI.h"
#include "AC2CharacterUI.h"
#include "AC2Explorer.h"
#include "AC2Portrait.h"
#include "AC2Assets.h"
#include "Engine/TextureRenderTarget2D.h"
#include "ImageUtils.h"
#include "AC2WorldGrid.h"
#include "ProceduralMeshComponent.h"
#include "GameFramework/SpringArmComponent.h"
#include "Widgets/SVirtualWindow.h"
#include "Input/HittestGrid.h"

void FAC2VR::Smoke()
{
    int32& Stage=Mode->ControllerStage;
    Mode->ControllerNext=Mode->ControllerTime+.22f;
    auto Fail=[&](FString Error){
        Mode->bControllerSmoke=false;
        Mode->FinishSmoke(false,FString::Printf(TEXT("VR stage %d - %s"),Stage,*Error));
    };
    if(!Preview || !Texture.IsValid() || !Player.IsValid() || Mode->Network)
    {Fail(TEXT("Expected local VR preview with no server connection"));return;}
    auto& UI=*HUD->GameUI;
    auto Tap=[&](double X,double Y)
    {
        auto& Ray=Aim[1];
        Ray.Valid=Ray.OnPanel=true; Ray.Pixel={X,Y};
        Input(EKeys::OculusTouch_Right_Trigger_Click,1,false);
        Input(EKeys::OculusTouch_Right_Trigger_Click,0,false);
    };
    auto Capture=[&](const TCHAR* File)
    {
        FImage Pixels;
        const auto Folder=FPaths::ProjectSavedDir()/TEXT("Diagnostics/VR");
        IFileManager::Get().MakeDirectory(*Folder,true);
        return FImageUtils::GetRenderTargetImage(Texture.Get(),Pixels) &&
            FImageUtils::SaveImageByExtension(*(Folder/File),Pixels);
    };
    switch(Stage)
    {
    case 0:
    {
        if(HUD->CharacterUI->CurrentScreen()!=SAC2CharacterUI::EScreen::Login)
        {Fail(TEXT("Missing login"));return;}
        if(UI.MapUI.PlacementSection!=TEXT("AC2.VR.Windows") || FCString::Strcmp(UI.WindowSizes(),TEXT("AC2.VR.WindowSizes"))!=0)
        {Fail(TEXT("VR window settings shared with desktop"));return;}
        // Locate a login text field through the same painted grid used by the controller.
        bool Found=false;
        for(int Y=100;Y<870 && !Found;Y+=12)for(int X=100;X<1200;X+=32)
        {
            auto Path=Window->GetHittestGrid().GetBubblePath(FVector2D(X,Y),0,false);
            if(!Path.IsEmpty() && Path.Last().Widget->GetType()=="SAC2TextEntry")
            {
                Tap(X,Y);
                Found=Path.Last().Widget->HasKeyboardFocus();
                if(Found)break;
            }
        }
        if(!Found){Fail(TEXT("No focusable login field on the VR surface"));return;}
        Tap(640,918);
        if(!Keyboard){Fail(TEXT("Login keyboard inaccessible"));return;}
        Tap(1130,KeyboardTop?330:910);
        FString Error;
        if(Keyboard || !Mode->StartSmokeAvatar(Error)){Fail(TEXT("Entry failed ")+Error);return;}
        break;
    }
    case 1:
        if(!Gameplay() || Player->IsHeld() || Mode->bWaiting || Mode->bRevealing)return;
        Input(EKeys::OculusTouch_Left_Thumbstick_Click,1,false);
        Input(EKeys::OculusTouch_Left_Thumbstick_Click,0,false);
        if(Page!=EPage::Views || !Blocked()){Fail(TEXT("VR menu did not take focus"));return;}
        break;
    case 2:
        if(!Capture(TEXT("Views.png"))){Fail(TEXT("Menu readback failed"));return;}
        Tap(256,320);
        if(!UI.InventoryOpen() || Page!=EPage::Closed){Fail(TEXT("Inventory tile failed"));return;}
        break;
    case 3:
    {
        const auto Bounds=UI.Native.Bounds(TEXT("InventoryCloseButton"));
        const auto Close=(Bounds.Min+Bounds.Max)/2;
        Tap(Close.X,Close.Y+AC2VR::Top);
        if(UI.InventoryOpen()){Fail(TEXT("Native inventory close missed"));return;}
        Tap(425,910);
        Tap(264,632);
        if(Player->bThirdPerson || Player->Body->IsVisible()){Fail(TEXT("First person failed"));return;}
        Tap(425,910);
        Tap(630,632);
        if(!Player->bThirdPerson || !Player->Body->IsVisible()){Fail(TEXT("Third person failed"));return;}
        const float Normal=Player->Boom->TargetArmLength;
        Tap(425,910);Tap(940,635);Tap(630,315);
        if(Player->Boom->TargetArmLength!=130.f){Fail(TEXT("Shoulder distance"));return;}
        SetView("Self");
        if(!FMath::IsNearlyEqual(FMath::Abs(FRotator::NormalizeAxis(Player->Boom->GetComponentRotation().Yaw-PC->GetControlRotation().Yaw)),180.,.01))
        {Fail(TEXT("Self camera"));return;}
        SetView("Ground");
        if(Player->Boom->GetComponentRotation().Pitch>-50){Fail(TEXT("Ground camera"));return;}
        SetView("Swing");
        if(Player->Boom->GetComponentRotation().Pitch>-30){Fail(TEXT("Side camera"));return;}
        SetView("Overhead");
        if(Player->Boom->TargetArmLength!=16000.f){Fail(TEXT("Overhead distance"));return;}
        SetView("Overhead");
        if(!Player->Boom->bUsePawnControlRotation || Player->Boom->TargetArmLength!=Normal)
        {Fail(TEXT("Restore zoom"));return;}
        Tap(425,910); Tap(1000,221);
        if(Page!=EPage::Bindings){Fail(TEXT("Bindings inaccessible"));return;}
        break;
    }
    case 4:
    {
        if(!Capture(TEXT("Controls.png"))){Fail(TEXT("Controls readback failed"));return;}
        Settings=AC2VR::FSettings();
        Tap(695,312); // open a list for X
        if(Choosing!=AC2VR::X){Fail(TEXT("Binding picker did not open"));return;}
        Tap(555,783); // cancel
        Tap(1058,312); // X from Inventory to Examine
        Tap(955,782);
        Input(EKeys::OculusTouch_Left_X_Click,1,false); Input(EKeys::OculusTouch_Left_X_Click,0,false);
        if(!UI.ShowStats || UI.InventoryOpen()){Fail(TEXT("Rebind was not dispatched"));return;}
        PC->CloseUI();
        Input(EKeys::OculusTouch_Left_Y_Click,1,false); Input(EKeys::OculusTouch_Left_Y_Click,0,false);
        if(!Mode->InCombat()){Fail(TEXT("Combat did not engage"));return;}
        Input(EKeys::OculusTouch_Left_Y_Click,1,false); Input(EKeys::OculusTouch_Left_Y_Click,0,false);
        if(Mode->InCombat()){Fail(TEXT("Combat did not disengage"));return;}
        Tap(425,910); Tap(263,519);
        break;
    }
    case 5:
        if(!Capture(TEXT("Keyboard.png"))){Fail(TEXT("Keyboard readback failed"));return;}
        if(!UI.HasChatFocus() || !Keyboard){Fail(TEXT("Chat did not acquire focus"));return;}
        if(KeyboardTop!=(UI.ChatRect().Bottom+AC2VR::Top>AC2VR::Height/2)){Fail(TEXT("Keyboard covers chat"));return;}
        Tap(640,KeyboardTop?118:698); // middle key of QWERTY row
        if(UI.Entry->Value().Len()!=1){Fail(TEXT("Keyboard did not enter a character"));return;}
        {
            const bool Before=KeyboardTop;
            Tap(953,Before?330:910);
            if(KeyboardTop==Before){Fail(TEXT("Cannot move keyboard"));return;}
        }
        Tap(290,KeyboardTop?326:906);
        if(!UI.Entry->Value().IsEmpty()){Fail(TEXT("Keyboard delete failed"));return;}
        Tap(1140,KeyboardTop?329:909);
        PC->CloseUI();
        if(Blocked() || UI.ChatActive()){Fail(TEXT("Chat did not return movement"));return;}

        break;
    case 6:
    {
        Menu(EPage::Views);
        Tap(505,217);
        if(Page!=EPage::Shortcuts){Fail(TEXT("Shortcut page inaccessible"));return;}
        const int32 Original=UI.ShortcutSet;
        UI.TestingShortcuts=true;
        Tap(937,631);
        const bool Next=UI.ShortcutSet==(Original+1)%10;
        Tap(634,631);
        UI.TestingShortcuts=false;
        if(!Next || UI.ShortcutSet!=Original){Fail(TEXT("Shortcut paging did not round-trip"));return;}
        Menu(EPage::Closed);
        break;
    }
    case 7:
    {
        for(int I:{1,2,3,5,7})
        {
            Menu(EPage::Views);
            Tap(264+325*(I%3),315+103*(I/3));
            if(!(I==1?UI.ShowStats:I==2?UI.ShowSkills:I==3?UI.ShowQuests:I==5?Mode->bMap:UI.OptionsOpen()))
            {Fail(FString::Printf(TEXT("Retail view %d failed"),I));return;}
            PC->CloseUI();
        }
        Mode->Network=MakeUnique<FAC2Network>(Mode);
        Mode->Network->Phase=TEXT("world");
        Mode->Network->PlayerId=Mode->Characters.Active()->Id;
        Menu(EPage::Views);
        Tap(640,421);
        const bool Social=UI.ShowSocial;
        if(Social)UI.Action("Social");
        Mode->Network.Reset();
        if(!Social){Fail(TEXT("Social tile failed"));return;}
        Menu(EPage::Views);
        Tap(645,786);
        if(Page!=EPage::Weapons){Fail(TEXT("Weapons menu inaccessible"));return;}
        break;
    }
    case 8:
    {
        if(!Capture(TEXT("Weapons.png"))){Fail(TEXT("Weapons readback failed"));return;}
        Tap(300,424);
        if(Settings.DrawLength!=55){Fail(TEXT("Draw calibration"));return;}
        Tap(958,424);
        Tap(930,790);
        if(Page!=EPage::Closed || Settings.DrawLength!=60){Fail(TEXT("Cannot close Weapons"));return;}
        if(!UI.SkillData.Get(0x5c2).IgnoreSharedReset || UI.SkillData.Get(0x621).IgnoreSharedReset ||
           UI.SkillData.Get(0x621).ResetSeconds!=2.f)
        {Fail(TEXT("Unexpected shared or individual reset flags"));return;}
        // Resolve the attack clips on the actual body graphs in this DAT.
        for(const auto& Avatar:Mode->CharacterCatalog.Avatars)
        {
            auto* Actor=Mode->GetWorld()->SpawnActor<AAC2Portrait>();
            FAC2AssetLibrary Body;
            FString Error;
            const bool Loaded=Body.Open(Mode->DatDirectory,Error) &&
                Body.DrawModel(Avatar.Physics,Actor,Actor->Body,Avatar.Resolve(Avatar.Defaults()));
            Actor->SetActorHiddenInGame(true);
            if(!Loaded){Actor->Destroy();Fail(TEXT("VR combat body fixture missing"));return;}
            float AnimationTime=0;
            struct FCue {uint32 ModeId,Action;};
            const FCue Moves[]={{0x4100000a,0x41000089},{0x4100000a,Avatar.Race==2?0x41000091u:0x41000077u},
                {Avatar.Race==2?0x41000015u:0x41000010u,0x410000e2},
                {Avatar.Race==2?0x41000015u:0x41000010u,Avatar.Race==2?0x410000e9u:0x4100007au},
                {0x41000010,0x410000f2},
                {0x41000011,0x410000b0},
                {0x41000011,Avatar.Race==4 || Avatar.Race==16?0x410000bcu:0x410000b9u},
                {0x41000011,0x410000b6}};
            for(const auto& Cue:Moves)
            {
                if(Avatar.Race==8 && Cue.ModeId!=0x4100000a)continue;
                if(Cue.Action==0x410000b6 && Avatar.Race!=1)continue;
                if(Cue.Action==0x410000f2 && Avatar.Race!=16)continue;
                const bool Played=Body.PlayBehavior(Cue.Action,Cue.ModeId);
                const auto Hooks=Body.StoryHookDelays(Cue.Action);
                const float Length=Body.BehaviorDuration(Cue.Action);
                UE_LOG(LogTemp,Display,TEXT("VR cue race=%u sex=%x action=%x length=%.4f hook=%.4f"),
                    Avatar.Race,Avatar.Sex,Cue.Action,Length,Hooks.Num()?Hooks[0]:-1.f);
                if(!Played || Length<=0 || (Hooks.Num() && (Hooks[0]<0 || Hooks[0]>Length)))
                {Actor->Destroy();Fail(TEXT("Invalid native combat timing"));return;}
                if(Avatar.Race==16 && Cue.ModeId==0x41000010)
                {
                    const bool Auto=Cue.Action==0x410000e2, Volley=Cue.Action==0x410000f2;
                    const uint32 Skill=Auto?0x5d3:Volley?0x61b:0x621;
                    const auto Instance=Body.BehaviorInstance(Cue.Action);
                    if(Hooks.Num()!=(Volley?3:1) || FMath::RoundToInt(Length*1000)!=(Auto?1433:1300))
                    {Actor->Destroy();Fail(TEXT("Empyrean orb hook or clip mismatch"));return;}
                    const float Start=AnimationTime;
                    for(int32 I=0;I<(Volley?2:1);++I)
                    {
                        const auto Hook=UI.SkillData.Hook(Skill,Auto?0:I+1);
                        const int32 Expected=Auto?1134:Volley?(I?671:350):837;
                        if(!Hook || Hook->AnimationHook!=uint32(I+1) || Hook->Missile.Speed!=35.f ||
                           FMath::RoundToInt(Hooks[I]*1000)!=Expected)
                        {Actor->Destroy();Fail(TEXT("Orb missile does not match the attachment cue"));return;}
                        const float At=Start+Hooks[I];
                        while(AnimationTime<At-.005f)
                        {
                            AnimationTime=FMath::Min(At-.005f,AnimationTime+.05f);
                            Body.Animate(AnimationTime,0);
                            const auto Count=Body.StoryHookCount(Instance);
                            if(!Count || *Count!=uint32(I))
                            {Actor->Destroy();Fail(TEXT("Orb released before its cue"));return;}
                        }
                        AnimationTime=At+.005f;
                        Body.Animate(AnimationTime,0);
                        const auto Count=Body.StoryHookCount(Instance);
                        if(!Count || *Count!=uint32(I+1))
                        {Actor->Destroy();Fail(TEXT("Orb release missed its cue"));return;}
                    }
                }
            }
            Actor->Destroy();
        }
        // A local pipe reads the actual bridge commands. The fixture never
        // starts a bridge process, signs in or modifies a saved character.
        Mode->Network=MakeUnique<FAC2Network>(Mode);
        auto& N=*Mode->Network;
        auto& Profile=*Mode->Characters.Active();
        N.Phase=TEXT("world");N.PlayerId=Profile.Id;N.InventoryKnown=true;
        if(!FPlatformProcess::CreatePipe(N.Read,N.Write,true)){Fail(TEXT("Create command pipe"));return;}
        auto Read=[&](){return FPlatformProcess::ReadPipe(N.Read);};
        auto Check=[&](const TCHAR* Action,const TCHAR* Field,const TCHAR* Label)
        {
            const auto Output=Read();
            const FString Key=FString::Printf(TEXT("\"command\":\"%s\""),Action);
            TArray<FString> Lines;
            Output.ParseIntoArrayLines(Lines);
            int32 Matches=0;
            bool SentPosition=false;
            for(const FString& Line:Lines)
            {
                if(Line.Contains(TEXT("\"command\":\"move\"")) && Line.Contains(TEXT("\"heading\"")) &&
                   Line.Contains(TEXT("\"position\"")) && Line.Contains(TEXT("\"motion\"")))SentPosition=true;
                if(!Line.Contains(Key))continue;
                const bool Aimed=FCString::Strcmp(Action,TEXT("skill"))==0 ||
                    (FCString::Strcmp(Action,TEXT("attack"))==0 && !N.MotionTarget.IsEmpty());
                if(Aimed && !SentPosition){Fail(TEXT("Attack missing preceding avatar motion"));return false;}
                if(Line.Contains(Field))++Matches;
            }
            if(Matches==1)return true;
            Fail(FString::Printf(TEXT("%s [%s] - %s"),Label,*Output,*Feedback));return false;
        };
        auto TapKey=[&](FKey Key){Input(Key,1,false);Input(Key,0,false);};
        const auto Trigger=EKeys::OculusTouch_Right_Trigger_Click;
        const auto Original=Profile.Items;
        auto Equip=[&](const TCHAR* Name,uint32 Stance)
        {
            uint32 Def=0;
            for(const auto& Pair:Mode->CharacterCatalog.Items)
                if(Pair.Value.Name==Name){Def=Pair.Key;break;}
            if(!Def){Fail(FString::Printf(TEXT("Missing starter %s"),Name));return false;}
            Player->SetNativeMode(Stance);
            Profile.Items.Reset();N.WornSlots.Reset();
            auto& Item=Profile.Items.AddDefaulted_GetRef();
            Item.NetworkId=FString::FromInt(Def);Item.Equipped=0x40;Item.Definition=Def;
            N.WornSlots.Add(Item.NetworkId,0x40);
            Aim[0]={};Aim[1]={};Aim[0].Tracked=Aim[1].Tracked=true;
            Grip[0]={{60,0,0},FQuat::Identity,true};Grip[1]={{55,0,0},FQuat::Identity,true};
            MessageUntil=0;
            TickWeapons(.016);
            return true;
        };
        // Closing the temporary social connection called ClearWorld, which holds the pawn.
        // Simulate world placement completing before feeding tracking samples.
        Player->SetHeld(false);
        Preview=false;
        Settings=AC2VR::FSettings();
        Head=FVector::ZeroVector;
        if(!Equip(TEXT("Rusty Sword"),0x4100000a))return;
        N.TargetId=TEXT("901");
        N.SetCombat(true);
        if(!Check(TEXT("attack"),TEXT("\"id\":\"0\""),TEXT("Draw stance with a selected enemy")))return;
        N.Combat=true;
        if(!CanFight())
        {
            Fail(FString::Printf(TEXT("Physical combat blocked pose=%d active=%d dead=%d hold=%d requested=%d drag=%d blocked=%d game=%d options=%d chat=%d ignored=%d"),
                HadPose,WasActive,Player->bDead,Player->IsHeld(),N.RequestedCombat(),Drag,Blocked(),Gameplay(),UI.OptionsOpen(),UI.ChatActive(),PC->IsMoveInputIgnored()));
            return;
        }
        uint32 Block=0;AC2::WorldBlock(Player->GetActorLocation(),Block);
        const auto Frame=WeaponFrame();
        const FString Id=TEXT("901");
        auto& Obj=*N.Objects.Add(Id,MakeUnique<FAC2Network::FObject>());
        auto* Actor=Mode->GetWorld()->SpawnActor<AActor>();
        auto* Mesh=NewObject<UProceduralMeshComponent>(Actor);
        Actor->AddInstanceComponent(Mesh);Actor->SetRootComponent(Mesh);
        Mesh->RegisterComponent();Actor->SetActorTransform(FTransform(FVector(115,0,0))*Frame);
        Mesh->CreateMeshSection(0,{{0,-64,-72},{0,64,-72},{0,0,72}},{0,1,2},{},{},{},{},false);
        Obj.Actor=Actor;Obj.Cell=(Block<<16)|1;Obj.Placed=true;Obj.Health=100;Obj.SelectionVitals=FAC2Network::FSelectionVitals();
        if(!N.Targetable(Id,Obj)){Fail(TEXT("Fixture target hidden"));return;}
        if(!N.WorldTargetAtRay(Frame.GetLocation(),Frame.GetUnitAxis(EAxis::X),nullptr,100.).IsEmpty())
        {Fail(TEXT("Melee ray exceeded weapon reach"));return;}
        auto& Self=*N.Objects.Add(N.PlayerId,MakeUnique<FAC2Network::FObject>());
        Self.Instance=7;
        auto Story=[&](const FString& Victim,bool Basic,int32 Request=-1)
        {
            auto Event=MakeShared<FJsonObject>();
            Event->SetStringField(TEXT("event"),TEXT("story"));
            Event->SetStringField(TEXT("id"),N.PlayerId);
            Event->SetStringField(TEXT("attacker"),N.PlayerId);
            Event->SetNumberField(TEXT("instance"),7);
            Event->SetStringField(TEXT("target"),Victim);
            Event->SetBoolField(TEXT("basic"),Basic);
            Event->SetBoolField(TEXT("animated"),true);
            if(Request>=0){Event->SetNumberField(TEXT("request"),Request);Event->SetNumberField(TEXT("skill"),0x60);}
            N.Handle(Event);
        };
        auto Finish=[&]()
        {
            auto Hit=MakeShared<FJsonObject>();Hit->SetStringField(TEXT("event"),TEXT("hit"));
            Hit->SetStringField(TEXT("id"),Id);Hit->SetNumberField(TEXT("damage"),0);
            Hit->SetStringField(TEXT("attacker"),N.PlayerId);N.Handle(Hit);
            Story(TEXT("999"),true);Story(Id,false);
            N.Attack();
            if(!Read().IsEmpty()){Fail(TEXT("Stray damage, story or Use changed the attack"));return false;}
            Story(Id,true);
            if(!Check(TEXT("stop_target"),TEXT("\"id\":\"901\""),TEXT("Targeted stop at launch")))return false;
            Story(Id,true);
            if(!Read().IsEmpty()){Fail(TEXT("Duplicate launch sent another stop"));return false;}
            return true;
        };
        N.Attack();
        if(!Read().IsEmpty()){Fail(TEXT("Use started automatic combat"));return;}
        for(int I=0;I<=20;++I){Grip[1].Position.Y=-40+4*I;TickWeapons(.016);}
        if(!Check(TEXT("attack"),TEXT("\"id\":\"901\""),TEXT("Swing contact")) || !Finish())return;

        auto Second=Profile.Items[0];Second.NetworkId=TEXT("919");Second.Equipped=0x80;
        Profile.Items.Add(Second);N.WornSlots.Add(Second.NetworkId,0x80);
        for(int I=0;I<=20;++I){Grip[0].Position.Y=-40+I*4;TickWeapons(.016);}
        if(!Check(TEXT("attack"),TEXT("\"id\":\"901\""),TEXT("Second weapon contact")) || !Finish())return;
        if(!Equip(TEXT("Sapling Bow"),0x41000010))return;
        TapKey(Trigger);
        if(!Read().IsEmpty()){Fail(TEXT("Bow tap fired"));return;}
        auto Pull=[&](FKey Key,int DrawIndex)
        {
            Grip[DrawIndex].Position={55,0,0};Grip[1-DrawIndex].Position={60,0,0};
            Input(Key,1,false);
            for(int I=1;I<=11;++I){Grip[DrawIndex].Position.X=55-I*5;TickWeapons(.016);}
        };
        Pull(Trigger,1);
        if(!Read().IsEmpty() || !Draw.Ready(60)){Fail(TEXT("Bow nock or hold"));return;}
        Input(Trigger,0,false);
        if(!Check(TEXT("attack"),TEXT("\"id\":\"901\""),TEXT("Draw release")) || !Finish())return;

        Pull(Trigger,1);
        Menu(EPage::Views);Menu(EPage::Closed);Input(Trigger,0,false);
        if(!Read().IsEmpty()){Fail(TEXT("Menu interruption fired"));return;}
        Pull(Trigger,1);
        Grip[0].Tracked=false;TickWeapons(.016);
        Input(Trigger,0,false);
        if(!Read().IsEmpty()){Fail(TEXT("Lost tracking fired"));return;}
        Grip[0].Tracked=true;
        Settings.Left=true;
        const auto Left=EKeys::OculusTouch_Left_Grip_Click;
        Pull(Left,0);
        Input(Left,0,false);
        if(!Check(TEXT("attack"),TEXT("\"id\":\"901\""),TEXT("Left grip release")) || !Finish())return;
        Settings.Left=false;
        Pull(Trigger,1);
        if(!Equip(TEXT("Javelin"),0x41000010))return;
        Input(Trigger,0,false);
        if(!Read().IsEmpty()){Fail(TEXT("Weapon swap fired"));return;}
        // Test an attachment with a real DAT hand socket and a known shaft.
        const auto Wielded=Profile.Items[0].NetworkId;
        auto& HeldObject=*N.Objects.Add(Wielded,MakeUnique<FAC2Network::FObject>());
        auto* Prop=Mode->GetWorld()->SpawnActor<AActor>();
        auto* Shaft=NewObject<UProceduralMeshComponent>(Prop);
        Prop->AddInstanceComponent(Shaft);Prop->SetRootComponent(Shaft);Shaft->RegisterComponent();
        Shaft->CreateMeshSection(0,{{0,0,-25},{1,0,70},{0,1,-25}},{0,1,2},{},{},{},{},false);
        HeldObject.Actor=Prop;HeldObject.Holding=4;HeldObject.Parent=N.PlayerId;
        SetView("First");TickWeapons(.016);
        FTransform Socket;FVector Anchor;
        if(!Player->HeldGrip(4,Anchor) || !PoseWeapon(Wielded,FVector(1.25),Socket) ||
            !Socket.TransformPosition(Anchor).Equals(WeaponFrame().TransformPosition(Grip[1].Position),.05))
        {Fail(TEXT("Weapon did not align with tracked grip"));return;}
        SetView("Third");
        if(PoseWeapon(Wielded,FVector(1),Socket)){Fail(TEXT("Third-person pose overridden"));return;}
        Input(Trigger,1,false);TickWeapons(.05);TickWeapons(.05);Input(Trigger,0,false);
        if(!Check(TEXT("attack"),TEXT("\"id\":\"901\""),TEXT("Javelin release")) || !Finish())return;
        if(!Equip(TEXT("Apprentice Staff"),0x41000011))return;
        N.Skills={{0x60,true,TEXT("0")},{0xcf,true,TEXT("0")},{4,true,TEXT("0")}};
        UI.ShortcutTopRow=0;UI.ShortcutRows=1;
        for(auto& Slot:UI.Shortcuts)Slot={};
        UI.Shortcuts[0]=FAC2Shortcut::ForSkill(0x60);
        UI.Shortcuts[1]=FAC2Shortcut::ForSkill(0xcf);
        const auto Choices=SpellList(true);
        if(Choices.Num()!=1 || Choices[0]!=0x60){Fail(TEXT("Caster equipment filter"));return;}
        TapKey(EKeys::OculusTouch_Right_A_Click);
        if(Spell!=0x60){Fail(TEXT("Select spell"));return;}
        Panel->Refresh();
        Spell=0;
        Tap(477,339);
        if(Spell!=0x60 || !Read().IsEmpty()){Fail(TEXT("Wrist selection failed or cast a spell"));return;}
        Tap(422,914);
        if(Page!=EPage::Views || !Read().IsEmpty()){Fail(TEXT("Panel triggered spell"));return;}
        Menu(EPage::Closed);Aim[1].OnPanel=false;
        N.Clock.Adopt(100.,FPlatformTime::Seconds());
        TapKey(Trigger);
        if(!Check(TEXT("skill"),TEXT("\"skill\":96"),TEXT("Spellcast")))return;
        TapKey(Trigger);
        if(!Read().IsEmpty()){Fail(TEXT("Repeated cast before bridge acknowledgement"));return;}
        auto Reply=[&](const TCHAR* Event,int32 Request)
        {
            auto J=MakeShared<FJsonObject>();J->SetStringField(TEXT("event"),Event);
            J->SetNumberField(TEXT("request"),Request);J->SetNumberField(TEXT("skill"),0x60);N.Handle(J);
        };
        Reply(TEXT("skill_requested"),3);Reply(TEXT("skill_finished"),2);
        TapKey(Trigger);
        if(!Read().IsEmpty()){Fail(TEXT("Repeated pending cast"));return;}
        Reply(TEXT("skill_finished"),3);
        N.SharedSkillReset={100.,1.};
        TapKey(Trigger);
        if(!Read().IsEmpty()){Fail(TEXT("Ignored shared recovery"));return;}
        N.Skills[0].ResetStarted=100.;
        N.Clock.Adopt(102.,FPlatformTime::Seconds());
        TapKey(Trigger);
        if(!Read().IsEmpty()){Fail(TEXT("Ignored starter DAT recovery"));return;}
        N.Clock.Adopt(105.1,FPlatformTime::Seconds());
        TapKey(Trigger);
        if(!Check(TEXT("skill"),TEXT("\"skill\":96"),TEXT("Cast after recovery")))return;
        Reply(TEXT("skill_requested"),4);
        Story(Id,false,4);
        if(!Check(TEXT("stop_target"),TEXT("\"id\":\"901\""),TEXT("Single starter cast")))return;
        Reply(TEXT("skill_finished"),4);
        // Selecting away while an attack waits in the server queue must
        // never transfer the repeat to the next target.
        Strike(Id);
        if(!Check(TEXT("attack"),TEXT("\"id\":\"901\""),TEXT("Retarget setup")))return;
        N.ClearTarget();
        const auto Cancelled=Read();
        if(!Cancelled.Contains(TEXT("stop_target")) ||
           Cancelled.Find(TEXT("stop_target"))>=Cancelled.Find(TEXT("\"command\":\"target\"")))
        {Fail(TEXT("Retarget failed to stop old target first"));return;}
        Profile.Items=Original;
        Preview=true;
        CancelWeapons();
        Mode->Network.Reset();
        Mode->bControllerSmoke=false;
        Mode->FinishSmoke(true,TEXT("AC2 VR menus, controls, views, primary and off-hand swings, bow, left grip, interrupted draws, hand socket, javelin, wrist, movement, retarget and spell recovery"));
        return;
    }
    }
    ++Stage;
}
#endif
