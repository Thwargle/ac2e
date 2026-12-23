#include "AC2VRPanel.h"
#include "AC2VR.h"
#include "AC2GameMode.h"
#include "AC2GameUI.h"
#include "Rendering/DrawElements.h"
#include "Styling/CoreStyle.h"

using namespace AC2VR;

void SAC2VRPanel::Construct(const FArguments& Args)
{
    Owner=Args._Owner;
    SetVisibility(EVisibility::HitTestInvisible);
    FString Error;
    if(Fonts.Open(Args._Directory,Error))
    {
        // Icefire and Legions use different IDs for the same western typefaces.
        const bool Icefire=Fonts.Has(0x4200010e);
        Title=Fonts.Get(Icefire?0x42000016:0x42000021);
        Label=Fonts.Get(Icefire?0x42000011:0x4200001d);
        Small=Fonts.Body(18);
    }
    Refresh();
}
FVector2D SAC2VRPanel::ComputeDesiredSize(float) const { return {Width,Height}; }
const SAC2VRPanel::FTile* SAC2VRPanel::At(FVector2D P) const
{
    return Tiles.FindByPredicate([&](const auto& T){return T.Bounds.ContainsPoint(P);});
}
bool SAC2VRPanel::Covers(FVector2D P) const
{
    return Frame.ContainsPoint(P) || At(P);
}
bool SAC2VRPanel::Click(FVector2D P)
{
    const auto VR=Owner.Pin();
    const auto* T=At(P);
    if(!VR || !T || !T->Enabled)return Covers(P);
    const auto Command=T->Command;
    const auto Text=T->Text;
    if(Command=="Type")VR->Type(Text);
    else VR->Do(Command,VR->Hand);
    Refresh();
    return true;
}

void SAC2VRPanel::Refresh()
{
    using Page=FAC2VR::EPage;
    const auto V=Owner.Pin();
    Tiles.Reset(); Heading.Reset(); Hint.Reset(); Frame=FSlateRect(-10,-10,-9,-9);
    if(!V || !V->HUD || V->Modal || V->Mode->WantsPortalSpace())return;
    const auto& S=V->Settings;
    auto Add=[&](int X0,int Y0,int W,int H,FString LabelText,FName Id,bool Enabled=true,bool Accent=false)
    {
        Tiles.Add({FSlateRect(X0,Y0,X0+W,Y0+H),MoveTemp(LabelText),Id,Enabled,Accent});
    };
    if(V->Page==Page::Closed)
    {
        if(!V->Keyboard)
        {
            Add(349,889,184,62,TEXT("Menu"),"Menu");
            Add(548,889,184,62,TEXT("Keyboard"),"Keyboard");
            Add(747,889,184,62,TEXT("Recenter"),"Center");
            if(V->Gameplay() && V->Mode->Network)
            {
                const auto& Net=*V->Mode->Network;
                if(!Net.TargetId.IsEmpty())Heading=Net.ObjectName(Net.TargetId);
                if(V->CanFight() && V->Weapon[0].Kind==EWeapon::Caster)
                {
                    // Anchor a selection-only copy of this bank by the raised
                    // support hand. Never mutate bindings or drag retail slots.
                    const auto& Support=V->Grip[S.Left?1:0];
                    const FVector Delta=Support.Position-V->Head;
                    const double Now=FPlatformTime::Seconds();
                    FVector2D AtHand;
                    if(Support.Tracked && Delta.Z>=-42 && Delta.Size()>18 &&
                       FVector::DotProduct(Delta.GetSafeNormal(),V->Look.Vector())>.88 &&
                       Project(V->Surface,S.Dimensions(),V->Head,Delta.GetSafeNormal(),AtHand))
                    {
                        if(Now>=WristUntil || (AtHand-WristPoint).Size()>85)WristPoint=AtHand;
                        WristUntil=Now+.38;
                    }
                    if(Support.Tracked && Now<WristUntil)
                    {
                        auto& UI=*V->HUD->GameUI;
                        const auto List=V->SpellList(true);
                        const int X0=FMath::Clamp(int(WristPoint.X)-200,16,Width-416);
                        const int Y0=FMath::Clamp(int(WristPoint.Y)-178,95,558);
                        for(int I=0;I<10;++I)
                        {
                            const int32 Slot=FAC2ShortcutGrid::Index(UI.ShortcutTopRow,I,UI.ShortcutRows);
                            const auto Skill=Slot>=0?UI.Shortcuts[Slot].Skill:0;
                            if(List.IsEmpty())break;
                            const bool OK=List.Contains(Skill);
                            Add(X0+80*(I%5),Y0+80*(I/5),76,76,FString::FromInt((I+1)%10),
                                OK?FName(*FString::Printf(TEXT("Prepare%u"),Skill)):NAME_None,OK,OK && Skill==V->Spell);
                        }
                        Add(X0,Y0+160,98,68,TEXT("<"),"SpellPrev");
                        Add(X0+100,Y0+160,196,68,V->Spell?UI.SkillData.Get(V->Spell).Name:TEXT("Spells"),NAME_None);
                        Add(X0+298,Y0+160,98,68,TEXT(">"),"SpellNext");
                    }
                }
                else WristUntil=0;
            }
            return;
        }
        const int TopY=V->KeyboardTop?0:580;
        Frame=FSlateRect(30,TopY,1250,TopY+380);
        const TArray<FString> Rows=V->Shift?
            TArray<FString>{TEXT("~!@#$%^&*()_+"),TEXT("QWERTYUIOP{}|"),TEXT("ASDFGHJKL:\""),TEXT("ZXCVBNM<>?")}:
            TArray<FString>{TEXT("`1234567890-="),TEXT("qwertyuiop[]\\"),TEXT("asdfghjkl;'"),TEXT("zxcvbnm,./")};
        for(int R=0;R<4;++R)
            for(int C=0;C<Rows[R].Len();++C)
                Add(640-Rows[R].Len()*45+C*90,TopY+13+R*72,83,65,Rows[R].Mid(C,1),"Type");
        Add(58,TopY+301,155,65,TEXT("Shift"),"Type",true,V->Shift);
        Add(221,TopY+301,155,65,TEXT("Delete"),"Type");
        Add(384,TopY+301,325,65,TEXT("Space"),"Type");
        Add(717,TopY+301,160,65,TEXT("Enter"),"Type",true,true);
        Add(885,TopY+301,160,65,TEXT("Move"),"Type");
        Add(1053,TopY+301,160,65,TEXT("Done"),"Keyboard");
        return;
    }

    const bool Play=V->Gameplay();
    Frame=FSlateRect(126,98,1154,860);
    Heading=TEXT("Dereth");
    Add(159,190,224,70,TEXT("Views"),"Views",true,V->Page==Page::Views);
    Add(405,190,224,70,TEXT("Shortcuts"),"Shortcuts",true,V->Page==Page::Shortcuts);
    Add(651,190,224,70,TEXT("Comfort"),"Comfort",true,V->Page==Page::Comfort);
    Add(897,190,224,70,TEXT("Controls"),"Bindings",true,V->Page==Page::Bindings);
    auto Tile=[&](int I,FString Text,FName Action,bool Enabled=true){
        Add(159+(I%3)*325,282+(I/3)*103,312,91,Text,Action,Enabled);
    };
    if(V->Page==Page::Views)
    {
        Tile(0,TEXT("Inventory"),"Inventory",Play);
        Tile(1,TEXT("Examine"),"Stats",Play);
        Tile(2,TEXT("Skills"),"Skills",Play);
        Tile(3,TEXT("Quests"),"Quests",Play);
        Tile(4,TEXT("Social"),"Social",Play && V->Mode->Network.IsValid());
        Tile(5,TEXT("Map"),"Map",Play);
        Tile(6,TEXT("Chat"),"Chat",Play);
        Tile(7,TEXT("Options"),"Options",Play);
        Tile(8,TEXT("Keyboard"),"Keyboard");
        Tile(9,TEXT("First person"),"First",Play);
        Tile(10,TEXT("Third person"),"Third",Play);
        Tile(11,TEXT("Cameras"),"Cameras",Play);
        Hint=Play?TEXT("Point and pull a trigger. Double-pull to use. Hold to drag."):TEXT("World views open after you enter Dereth.");
    }
    else if(V->Page==Page::Cameras)
    {
        Heading=TEXT("Camera");
        Tile(0,TEXT("First person"),"First",Play);
        Tile(1,TEXT("Shoulder"),"Shoulder",Play);
        Tile(2,TEXT("Third person"),"Third",Play);
        Tile(3,TEXT("Look at self"),"Self",Play);
        Tile(4,TEXT("Look at ground"),"Ground",Play);
        Tile(5,TEXT("Swing left"),"Swing",Play);
        Tile(6,TEXT("Overhead map"),"Overhead",Play);
        Tile(7,TEXT("Zoom in"),"ZoomIn",Play);
        Tile(8,TEXT("Zoom out"),"ZoomOut",Play);
        Tile(9,TEXT("Map"),"Map",Play);
        Tile(10,TEXT("Comfort"),"Comfort");
        Tile(11,TEXT("Back to views"),"Views");
        Hint=TEXT("Look down in raised views. Choose the same preset again to return.");
    }
    else if(V->Page==Page::Weapons)
    {
        Heading=TEXT("Weapons");
        Tile(0,S.Motion?TEXT("Motion on"):TEXT("Motion off"),"Motion");
        Tile(1,S.Left?TEXT("Left hand"):TEXT("Right hand"),"Hand");
        Tile(2,V->Mode->InCombat()?TEXT("Leave combat"):TEXT("Enter combat"),"Combat",Play);
        Tile(3,TEXT("Shorter draw"),"ShortDraw",S.DrawLength>35);
        Tile(4,FString::Printf(TEXT("Draw  %d cm"),S.DrawLength),NAME_None);
        Tile(5,TEXT("Longer draw"),"LongDraw",S.DrawLength<85);
        const bool Ready=Play && !V->SpellList().IsEmpty();
        Tile(6,TEXT("Previous spell"),"SpellPrev",Ready);
        Tile(7,Ready && V->Spell?V->HUD->GameUI->SkillData.Get(V->Spell).Name:TEXT("No spell chosen"),NAME_None);
        Tile(8,TEXT("Next spell"),"SpellNext",Ready);
        Tile(9,TEXT("Previous bar"),"ShortcutUp",Play);
        Tile(10,Play?FString::Printf(TEXT("Bar  %d"),V->HUD->GameUI->ShortcutSet+1):TEXT("Shortcut bar"),"Shortcuts",Play);
        Tile(11,TEXT("Next bar"),"ShortcutDown",Play);
        Hint=TEXT("Enter combat to swing, draw a bow or cast. Raise the other hand to see spells.");
    }
    else if(V->Page==Page::Comfort)
    {
        Tile(0,S.Smooth?TEXT("Smooth turn"):TEXT("Snap turn 30"),"Turn");
        Tile(1,S.Head?TEXT("Follow head"):TEXT("Follow body"),"Heading");
        Tile(2,S.Swap?TEXT("Move with right"):TEXT("Move with left"),"Swap");
        Tile(3,S.Walk?TEXT("Walk"):TEXT("Run"),"Walk");
        Tile(4,FString::Printf(TEXT("Speed  %d%%"),S.Speed*25),"Speed");
        Tile(5,S.Left?TEXT("Left pointer"):TEXT("Right pointer"),"Hand");
        Tile(6,TEXT("Zoom in"),"ZoomIn",Play);
        Tile(7,TEXT("Zoom out"),"ZoomOut",Play);
        Tile(8,S.First?TEXT("First person"):TEXT("Third person"),"View",Play);
        Tile(9,TEXT("Smaller panel"),"Smaller",S.Size>0);
        Tile(10,TEXT("Larger panel"),"Larger",S.Size<3);
        Tile(11,TEXT("Recenter"),"Center");
        Hint=TEXT("Select a setting to change it. Push the turn stick up or down to scroll.");
    }
    else if(V->Page==Page::Bindings && V->Choosing!=INDEX_NONE)
    {
        Heading=Controls[V->Choosing].Label;
        for(int I=0;I<12;++I)
        {
            const int Id=V->CommandPage*12+I;
            if(!Commands().IsValidIndex(Id))break;
            const auto& Choice=Commands()[Id];
            Add(159+(I%3)*325,282+(I/3)*103,312,91,Choice.Label,FName(*FString::Printf(TEXT("Assign%d"),Id)),
                true,S.Actions[V->Choosing]==Choice.Id);
        }
        Hint=FString::Printf(TEXT("Pick an action for %s.   Page %d of %d"),Controls[V->Choosing].Label,
            V->CommandPage+1,FMath::DivideAndRoundUp(Commands().Num(),12));
        Add(159,759,272,72,TEXT("More actions"),"MoreActions");
        Add(444,759,272,72,TEXT("Cancel"),"CancelBinding");
    }
    else if(V->Page==Page::Bindings)
    {
        for(int I=0;I<5;++I)
        {
            const int Id=I+(V->PageTwo?5:0);
            const int Row=278+I*82;
            Add(159,Row,270,72,Controls[Id].Label,NAME_None);
            Add(448,Row,95,72,TEXT("<"),FName(*FString::Printf(TEXT("Prev%d"),Id)));
            const auto* Choice=Commands().FindByPredicate([&](auto& C){return C.Id==S.Actions[Id];});
            const auto Next=FName(*FString::Printf(TEXT("Next%d"),Id));
            Add(553,Row,463,72,Choice?Choice->Label:TEXT("Unbound"),FName(*FString::Printf(TEXT("Choose%d"),Id)),true,true);
            Add(1026,Row,95,72,TEXT(">"),Next);
        }
        Hint=TEXT("Select an action to rebind it. Menu and F10 open VR controls.");
        Add(159,759,272,72,V->PageTwo?TEXT("Buttons 1 - 5"):TEXT("Buttons 6 - 10"),"More");
        Add(444,759,272,72,TEXT("Reset controls"),"Defaults");
    }
    else
    {
        TArray<FString> Labels;
        const int32 Bar=V->ShortcutLabels(Labels);
        Heading=FString::Printf(TEXT("Bar %d"),Bar);
        Hint=TEXT("Use an assigned shortcut or switch bars.");
        for(int I=0;I<10;++I)
        {
            const auto& Name=Labels[I];
            const FString Short=Name.Len()>14?Name.Left(13)+TEXT("..."):Name;
            Tile(I,FString::Printf(TEXT("%d   %s"),(I+1)%10,Name.IsEmpty()?TEXT("Empty"):*Short),
                FName(*FString::Printf(TEXT("Slot%d"),I+1)),Play && !Name.IsEmpty());
            if(!Name.IsEmpty() && (Tiles.Last().Bounds.ContainsPoint(V->Aim[0].Pixel) ||
                Tiles.Last().Bounds.ContainsPoint(V->Aim[1].Pixel)))Hint=Name;
        }
        Tile(10,TEXT("Previous bar"),"ShortcutUp",Play);
        Tile(11,TEXT("Next bar"),"ShortcutDown",Play);
    }
    if(V->Page==Page::Comfort)Add(159,759,272,72,TEXT("Cameras"),"Cameras",Play);
    else if(V->Page!=Page::Bindings)Add(159,759,272,72,TEXT("Recenter"),"Center");
    if(V->Page!=Page::Bindings && V->Page!=Page::Weapons)Add(444,759,272,72,TEXT("Weapons"),"Weapons");
    Add(849,759,272,72,TEXT("Done"),"Dismiss",true,true);
}

int32 SAC2VRPanel::OnPaint(const FPaintArgs&,const FGeometry& G,const FSlateRect&,FSlateWindowElementList& Out,
                           int32 L,const FWidgetStyle&,bool) const
{
    const auto V=Owner.Pin();
    if(!V || !V->HUD || V->Mode->WantsPortalSpace())return L;
    const FLinearColor Brass(.50f,.33f,.105f),Gold(1,.85f,.49f),Ink(.012f,.009f,.008f,.97f),Ivory(1,.94f,.73f);
    auto Box=[&](int Z,FSlateRect R,FLinearColor Tint,const FSlateBrush* Brush=nullptr)
    {
        FSlateDrawElement::MakeBox(Out,L+Z,G.ToPaintGeometry(FVector2f(R.Right-R.Left,R.Bottom-R.Top),
            FSlateLayoutTransform(FVector2f(R.Left,R.Top))),Brush?Brush:FCoreStyle::Get().GetBrush("WhiteBrush"),ESlateDrawEffect::None,Tint);
    };
    auto Inset=[](FSlateRect R,int D){return FSlateRect(R.Left+D,R.Top+D,R.Right-D,R.Bottom-D);};
    auto Text=[&](FSlateRect R,const FString& Line,TSharedPtr<FAC2Font> Font,FLinearColor Color){
        if(Line.IsEmpty())return;
        if(Font)
        {
            const float TargetHeight=Font==Title?36.f:Font==Small?23.f:28.f;
            const float Span=FMath::Max(1.f,Font->Width(Line));
            const float Scale=FMath::Min(TargetHeight/Font->Height,(R.Right-R.Left-8)/Span);
            const auto Geometry=G.MakeChild(FVector2D(Width/Scale,Height/Scale),FSlateLayoutTransform(Scale));
            const FVector2D AtPoint(FMath::RoundToInt((R.Left+R.Right-Span*Scale)*.5),
                                    FMath::RoundToInt((R.Top+R.Bottom-Font->Height*Scale)*.5));
            Font->Draw(Out,L+7,Geometry,Line,(AtPoint+FVector2D(1,2))/Scale,FLinearColor::Black);
            Font->Draw(Out,L+8,Geometry,Line,AtPoint/Scale,Color);
        }
        else
            FSlateDrawElement::MakeText(Out,L+8,G.ToPaintGeometry(FVector2f(R.Right-R.Left,32),
                FSlateLayoutTransform(FVector2f(R.Left+12,(R.Top+R.Bottom)/2-14))),Line,
                FCoreStyle::GetDefaultFontStyle("Bold",16),ESlateDrawEffect::None,Color);
    };
    if(Frame.Left>0)
    {
        Box(0,Frame,Brass); Box(1,Inset(Frame,3),Ink); Box(2,Inset(Frame,7),Brass); Box(3,Inset(Frame,8),Ink);
        if(auto* Background=V->Art(0x410002ec))
            Box(3,Inset(Frame,9),FLinearColor(.115f,.095f,.073f,1),Background);
        if(!Heading.IsEmpty())
        {
            for(int X0:{155,786})Box(4,FSlateRect{float(X0),143,float(X0+339),145},Brass);
            Text(FSlateRect{500,108,780,179},Heading,Title,Gold);
            Text(FSlateRect{148,692,1132,749},Hint,Small,Ivory);
        }
    }
    else if(!Heading.IsEmpty())
    {
        Box(0,FSlateRect{345,13,935,75},Ink);
        Text(FSlateRect{345,13,935,67},Heading.Left(42),Label,Gold);
        const auto Vitals=V->Mode->Network->SelectedVitals();
        if(Vitals && Vitals->MaxHealth>0)
        {
            const float Health=FMath::Clamp(Vitals->Health/Vitals->MaxHealth,0.f,1.f);
            Box(4,FSlateRect{351,61,929,70},Brass);
            Box(5,FSlateRect{352,62,928,69},Ink);
            if(Health>0)Box(6,FSlateRect{352,62,352+576*Health,69},FLinearColor(.88f,.12f,.085f));
        }
    }
    if(V->Page==FAC2VR::EPage::Closed && !V->Keyboard)
    {
        const FString Status=V->WeaponStatus();
        if(!Status.IsEmpty())
        {
            Box(1,FSlateRect{380,744,900,800},Brass);
            Box(2,FSlateRect{382,746,898,798},Ink);
            Text(FSlateRect{392,746,888,795},Status,Label,Ivory);
            if(V->Draw.Button!=INDEX_NONE)
            {
                const float Progress=V->Draw.Power(V->Settings.DrawLength);
                if(Progress>0)Box(4,FSlateRect{382,792,382+516*Progress,798},Gold);
            }
        }
    }
    const auto* Left=At(V->Aim[0].Pixel);
    const auto* Right=At(V->Aim[1].Pixel);
    for(const auto& T:Tiles)
    {
        auto R=T.Bounds;
        const bool Hot=T.Enabled && !T.Command.IsNone() && (&T==Left || &T==Right);
        const bool Framed=!T.Command.IsNone() && R.Right-R.Left>150 && !V->Keyboard;
        const auto* Trim=Framed?V->Art(Hot?0x41001a8a:0x41001a8d):nullptr;
        if(Trim)
        {
            // Keep the illuminated gold face for hover, with dark ink for contrast.
            const auto Tint=!T.Enabled?FLinearColor(.49f,.44f,.38f):
                T.Accent?FLinearColor(.60f,.82f,1.f):FLinearColor::White;
            Box(5,R,Tint,Trim);
            const float Edge=FMath::Min(50.f,(R.Right-R.Left)*.17f);
            R.Left+=Edge; R.Right-=Edge;
            if(T.Accent && R.Top==190)Box(6,FSlateRect{R.Left,R.Bottom-7,R.Right,R.Bottom-4},Gold);
        }
        else
        {
            Box(4,R,Hot?Gold:Brass);
            Box(5,Inset(R,2),Hot?FLinearColor(.35f,.19f,.025f):T.Accent?FLinearColor(.025f,.078f,.21f):FLinearColor(.022f,.023f,.035f,.98f));
            Box(6,FSlateRect{R.Left+5,R.Top+4,R.Right-5,R.Top+5},Hot?Ivory:Brass);
        }
        const FString Command=T.Command.ToString();
        if(Command.StartsWith(TEXT("Prepare")))
        {
            const auto& Info=V->HUD->GameUI->SkillData.Get(FCString::Atoi(*Command.Mid(7)));
            if(Info.Icon)if(const auto* Image=V->Art(Info.Icon))
            {
                Box(7,Inset(R,7),FLinearColor::White,Image);
                continue;
            }
        }
        if(const auto* Brush=V->Icon(T.Command))
        {
            Box(6,FSlateRect{R.Left-2,R.Top+23,R.Left+42,R.Top+67},FLinearColor::White,Brush);
            R.Left+=42;
        }
        const auto Foreground=!T.Enabled?FLinearColor(.58f,.53f,.46f):Hot && Trim?Ink:T.Accent?Gold:Ivory;
        Text(R,T.Text,Label,Foreground);
    }
    for(int I=0;I<2;++I)
    {
        const auto& Ray=V->Aim[I];
        if(!Ray.OnPanel)continue;
        const float X0=Ray.Pixel.X,Y0=Ray.Pixel.Y;
        const auto Color=I?Gold:FLinearColor(.23f,.88f,1);
        if(I==V->Hand && !V->PointedName.IsEmpty() && Frame.Left<0)
        {
            const float CenterX=FMath::Clamp(X0,188.f,Width-188.f);
            const float TopY=Y0>70?Y0-63:Y0+21;
            const FSlateRect Name(CenterX-185,TopY,CenterX+185,TopY+41);
            Box(5,Name,Ink);
            Text(Name,V->PointedName.Left(36),Small,Color);
        }
        for(int D:{-1,1})
        {
            Box(9,FSlateRect{X0+D*9-4,Y0-2,X0+D*9+4,Y0+2},Color);
            Box(9,FSlateRect{X0-2,Y0+D*9-4,X0+2,Y0+D*9+4},Color);
        }
        Box(10,FSlateRect{X0-1,Y0-1,X0+1,Y0+1},FLinearColor::White);
    }
    return L+10;
}
