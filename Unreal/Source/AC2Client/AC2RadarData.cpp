#include "AC2RadarData.h"
#include "AC2AssetReader.h"
#include "Misc/Paths.h"

namespace
{
// RGBAColor::GetColor32 truncates display channels. Slate expects linear tints.
FLinearColor RadarRGB(float R,float G,float B)
{
    return FLinearColor::FromSRGBColor(FColor(uint8(R*255),uint8(G*255),uint8(B*255)));
}
FLinearColor RadarARGB(uint32 V)
{
    return FLinearColor::FromSRGBColor(FColor(V));
}
}

AC2Radar::FLook AC2Radar::Resolve(FLook Look,int64 Health,TOptional<uint32> Shape,TOptional<bool> Selectable,
                                TOptional<uint32> Color,const FContext& Context)
{
    if(Health==0 && Look.Category==Monsters){
        const auto Previous=Look;Look=DefaultLook(Items);Look.Selectable=Previous.Selectable;
        if(Previous.Shape==0x4000000b)Look.Shape=Previous.Shape;
    }
    if(Shape.IsSet() && Look.Category!=Players && Look.Style!=EStyle::FixedPoint)Look.Shape=*Shape;
    if(Selectable.IsSet())Look.Selectable=*Selectable;
    if(Color.IsSet())Look.Color=RadarARGB(*Color);
    else if(Look.Category==Players){
        if(Context.Fellow)Look.Color=FLinearColor::Green;
        else if(Context.SameMonarch)Look.Color=RadarRGB(0,1,.78f);
        else if(Context.Hostile)Look.Color=FLinearColor::Red;
        else if(Context.SameFaction)Look.Color=RadarRGB(.94f,.47f,.61f);
    }
    else if(Look.Style==EStyle::Corpse && Context.LootClaim)Look.Color=RadarRGB(1,.4f,1);
    else if(Look.Category==Monsters){
        if(Look.Style==EStyle::OwnerOnly){
            if(!Look.CustomColor && Context.Summoned && !Context.OwnSummon)Look.Shape=0x4000000b;
        }
        else if(Look.Style==EStyle::Standard){
            if(Context.OwnSummon)Look.Color=FLinearColor::Yellow;
            else if(Context.Summoned)Look.Color=Context.Hostile?FLinearColor::Red:RadarRGB(.7f,.7f,0);
            else if(!Look.CustomColor){
                const bool Higher=Context.Level.Get(Look.Level)>Context.ViewerLevel;
                const bool Group=Context.Group.Get(Look.Group);
                Look.Color=Group?RadarRGB(.75f,Higher?0:.39f,0):RadarRGB(1,Higher?0:.64f,0);
            }
        }
    }
    return Look;
}

AC2Radar::FLook AC2Radar::DefaultLook(uint32 Category)
{
    FLook L;L.Category=Category;
    switch(Category){
    case Monsters:L.Shape=0x40000004;L.Color=FLinearColor(1,0,0);break;
    case NPCs:L.Shape=0x40000007;L.Color=FLinearColor(1,1,0);break;
    case Players:L.Shape=0x40000002;break;
    case Portals:L.Shape=0x40000005;L.Color=RadarRGB(.75f,.27f,1);break;
    case Lifestones:L.Shape=0x40000006;L.Color=RadarRGB(0,.4f,1);break;
    case Items:L.Shape=0x40000001;break;
    }
    return L;
}
TArray<FIntPoint> AC2Radar::Pixels(uint32 Shape,bool Selected)
{
    TArray<FIntPoint> Result;
    if(Shape<0x40000001 || Shape>0x4000000a)return Result;
    const uint32 S=Shape&255;
    for(int32 Y=-1;Y<=1;++Y)for(int32 X=-1;X<=1;++X){
        const bool Center=X==0&&Y==0,Edge=(X==0)!=(Y==0),Corner=X!=0&&Y!=0;
        if((S==1&&Center)||S==2||(S==3&&(Center||Edge))||(S==4&&(Center||Corner))||
           (S==5&&!Center)||(S==6&&(X==-1||(X==0&&Y==1)))||(S==7&&Edge)||
           (S==8&&Corner)||(S==9&&(Y==-1||X==0))||(S==10&&((Y==-1&&X!=0)||Y==1)))
            Result.Add(FIntPoint(X,Y));
    }
    if(Selected)for(int32 I=-2;I<=2;++I){
        Result.Add(FIntPoint(I,-3));Result.Add(FIntPoint(I,3));
        Result.Add(FIntPoint(-3,I));Result.Add(FIntPoint(3,I));
    }
    return Result;
}
bool FAC2RadarData::DecodeClasses(TConstArrayView<uint8> Bytes)
{
    Parents.Reset();FAC2AssetReader R(Bytes);
    if(R.Word()!=0x56000005 || R.Word()!=0x1a015342 || R.Word()!=15)return false;
    TArray<FIntPoint> Exports;
    while(R.Good && R.Left()){
        const uint32 Tag=R.Word(),Length=R.Word();const int32 Start=R.Pos;
        if(!R.Take(Length))return false;
        if(Tag==4){
            FAC2AssetReader E(MakeArrayView(R.Data.GetData()+Start,int32(Length)));
            const int32 Count=E.Count(32);
            for(int32 I=0;I<Count && E.Good;++I){
                E.String();E.String();E.Take(12);const uint32 Id=E.Word(),Parent=E.Word();
                Exports.Add(FIntPoint(Id,Parent));
                const int32 Fields=E.Count(9);
                for(int32 J=0;J<Fields && E.Good;++J){E.String();E.Take(5);E.Align();}
                const int32 Functions=E.Count(24);
                for(int32 J=0;J<Functions && E.Good;++J){E.String();E.Take(16);const int32 N=E.Count();E.Take(int64(N)*4);}
            }
            if(!E.End())return false;
        }
        R.Align();
    }
    if(!R.End() || Exports.IsEmpty())return false;
    for(const auto& E:Exports)if(Exports.IsValidIndex(E.Y))Parents.Add(E.X,Exports[E.Y].X);
    return !Parents.IsEmpty();
}
AC2Radar::FLook FAC2RadarData::ClassLook(uint32 Package) const
{
    using namespace AC2Radar;
    // WLib InqRadarLook (0x00b400c4, slot 454). The two script libraries
    // retain the common classes but assign different IDs to specialized roots.
    const bool Later=Parents.FindRef(4457)==14155;
    TSet<uint32> Seen;
    while(Package && !Seen.Contains(Package)){
        Seen.Add(Package);
        if(Package==(Later?10307u:15225u) || Package==(Later?10310u:13527u) ||
           Package==(Later?10306u:15335u))return DefaultLook(NPCs);
        if(Package==(Later?10291u:14031u) || Package==(Later?10296u:12449u))return DefaultLook(Monsters);
        if(Package==(Later?6961u:11814u))return DefaultLook(Lifestones);
        if(Package==(Later?10257u:14543u)){
            auto L=DefaultLook(Portals);L.Shape=0x40000007;return L;
        }
        if(Package==(Later?10252u:15846u)){
            auto L=DefaultLook(Items);L.Color=RadarRGB(1,.4f,1);return L;
        }
        if(Package==(Later?10292u:11670u)){
            auto L=DefaultLook(Monsters);L.Style=EStyle::OwnerOnly;L.Color=RadarRGB(0,0,.75f);return L;
        }
        if(Later && Package==10301){
            auto L=DefaultLook(NPCs);L.Style=EStyle::FixedPoint;L.Shape=0x40000001;L.Color=FLinearColor::White;return L;
        }
        switch(Package){
        case 4457:return DefaultLook(Monsters);
        case 4455:{auto L=DefaultLook(Monsters);L.Style=EStyle::WhiteMonster;L.Color=FLinearColor::White;return L;}
        case 5027:case 5028:return DefaultLook(NPCs);
        case 6820:return DefaultLook(Players);
        case 403:return DefaultLook(Portals);
        case 400:return DefaultLook(Lifestones);
        case 386:{auto L=DefaultLook(Items);L.Style=EStyle::Corpse;return L;}
        case 6825:case 391:return DefaultLook(Items);
        }
        Package=Parents.FindRef(Package);
    }
    return {};
}
uint32 FAC2RadarData::Category(uint32 Package) const
{
    return ClassLook(Package).Category;
}
bool FAC2RadarData::Open(const FString& Directory,FString& Error)
{
    Looks.Reset();Types.Reset();Parents.Reset();TArray<uint8> Bytes;
    if(!Portal.Open(FPaths::Combine(Directory,TEXT("portal.dat")),1,Error) ||
       !Portal.Read(0x56000005,Bytes,Error) || !DecodeClasses(Bytes) ||
       !Portal.Read(0x34000000,Bytes,Error))return false;
    FAC2AssetReader R(MoveTemp(Bytes));if(R.Word()!=0x34000000)return false;R.Take(8);
    const int32 Names=R.Count(6);for(int32 I=0;I<Names && R.Good;++I){R.Word();R.String();}
    const uint32 Count=R.Word()&65535;if(Count>uint32(R.Left()/24))return false;
    for(uint32 I=0;I<Count;++I){const uint32 Key=R.Word(),Type=R.Word();Types.Add(Key,Type&65535);R.Take(16);}
    return R.Good;
}
AC2Radar::FLook FAC2RadarData::Look(uint32 Entity)
{
    if(const auto* L=Looks.Find(Entity))return *L;
    TSet<uint32> Seen;const auto L=ReadEntity(Entity,Seen);Looks.Add(Entity,L);return L;
}
AC2Radar::FLook FAC2RadarData::ReadEntity(uint32 Entity,TSet<uint32>& Seen)
{
    if(Entity>>24!=0x47)return ClassLook(Entity);
    if(Seen.Contains(Entity)||Seen.Num()>=32)return {};
    Seen.Add(Entity);TArray<uint8> Bytes;FString Error;
    if(!Portal.Read(Entity,Bytes,Error))return {};
    FAC2AssetReader R(MoveTemp(Bytes));const uint32 Flags=R.Word();if(Flags&~511u)return {};
    if(Flags&1)R.Word();if(Flags&2)R.Word();if(Flags&4)R.Take(8);
    const uint32 Base=(Flags&8)?R.Word():0;
    auto L=ReadEntity(Base,Seen);
    if(Flags&16)R.Take(64);if(Flags&32)R.Take(12);
    if(Flags&128){
        bool LegacyNPC=false;
        const int32 Groups=R.Count(8);
        for(int32 G=0;G<Groups && R.Good;++G){
            R.Word();const int32 Count=R.Count(8);
            for(int32 I=0;I<Count && R.Good;++I){
                const uint32 Key=R.Word(),Type=Types.FindRef(Key);uint32 V=0;
                // The older schema also has 32-bit NPC_DeathEffect1 and
                // GameplayStatistics_DeathExperience after AI_NPCTable.
                if(LegacyNPC && (Key==0x410001a9 || Key==0x41000172)){R.Word();continue;}
                switch(Type){
                case 1:case 2:case 3:case 5:case 7:case 8:case 11:V=R.Word();break;
                case 4:R.Take(12);break;
                case 6:{
                    // Five older Legions templates still store AI_NPCTable as
                    // a numeric key. Require a valid following field boundary.
                    if(Key==0x41000189 && R.Left()>=8){
                        const uint32 Table=AC2::U32(R.Data.GetData()+R.Pos);
                        const uint32 Next=AC2::U32(R.Data.GetData()+R.Pos+4);
                        if(Table>2 && Table<=255 && (I+1<Count?Types.Contains(Next):
                            G+1<Groups && Next>>24==0x40)){LegacyNPC=true;R.Word();break;}
                    }
                    R.String();break;
                }
                case 9:R.Take(44);break;
                case 10:{R.Take(8);const uint32 F=R.Word();if(F>>16)R.String(2);if(F&65535)R.Good=false;break;}
                case 13:V=R.Word();R.Word();break;
                case 14:R.Take(32);break;
                default:R.Good=false;break;
                }
                if(Key==0x41000173)L.Level=int32(V); // GameplayStatistics_Level
                if(Key==0x4100020d)L.Group=V!=0; // NPC_IsGroupMonster
                if(Key==0x41000292 && L.Category!=AC2Radar::Players && L.Style!=AC2Radar::EStyle::FixedPoint)
                    L.Shape=V; // RadarBlip -> quality 0x268
                if(Key==0x410000c8)L.Selectable=V!=0;
                if(Key==0x410002bb){L.Color=RadarARGB(V);L.CustomColor=true;}
            }
        }
    }
    if(Flags&64)R.Word();if(Flags&256)R.String();
    return R.End()?L:AC2Radar::FLook();
}
