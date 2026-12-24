//! Device protocols, one file each.

use fleet_core::pipeline::Protocol;

mod accent;
mod adm;
mod ais;
mod alematics;
mod anytrek;
mod apel;
mod aplicom;
mod appello;
mod aquila;
mod ardi01;
mod arknav;
mod arknavx8;
mod armoli;
mod arnavi;
mod astra;
mod at2000;
mod atrack;
mod auro;
mod austinnb;
mod autofon;
mod autograde;
mod autotrack;
mod avema;
mod avl301;
mod b2316;
mod bce;
mod blackkite;
mod blue;
mod r#box;
mod bstpl;
mod bws;
mod c2stek;
mod calamp;
mod carcell;
mod carscop;
mod cartrack;
mod castel;
mod cautela;
mod cellocator;
mod cguard;
mod cityeasy;
mod continental;
mod cradlepoint;
mod dingtek;
mod disha;
mod dmt;
mod dmthttp;
mod dolphin;
mod dragino;
mod dsf22;
mod dualcam;
mod dway;
mod easytrack;
mod eelink;
mod egts;
mod enfora;
mod ennfu;
mod envotech;
mod eseal;
mod esky;
mod extremtrac;
mod fifotrack;
mod fleetguide;
mod flespi;
mod flexapi;
mod flexcomm;
mod flexiblereport;
mod flextrack;
mod fox;
mod freedom;
mod freematics;
mod futureway;
mod g1rus;
mod galileo;
mod gator;
mod genx;
mod gl100;
mod gl200;
mod gl601;
mod globalsat;
mod globalstar;
mod gnx;
mod gosafe;
mod gotop;
mod gps056;
mod gps103;
mod gpsgate;
mod gpsmarker;
mod gpsmta;
mod granit;
mod gs100;
mod gt02;
mod gt06;
mod gt30;
mod h02;
mod haicom;
mod homtecs;
mod hoopo;
mod huasheng;
mod hunterpro;
mod hyn600;
mod idpl;
mod intellitrac;
mod iotm;
mod its;
mod ivt401;
mod jido;
mod jimiphoto;
mod jmak;
mod jpkorjar;
mod jt1078;
mod jt600;
mod jt808;
mod kenji;
mod khd;
mod l100;
mod laipac;
mod leafspy;
mod m2c;
mod m2m;
mod maestro;
mod manpower;
mod mavlink2;
mod maxpb;
mod megastek;
mod meiligao;
mod meitrack;
mod mictrack;
mod milesmate;
mod minifinder;
mod minifinder2;
mod mobilogix;
mod moovbox;
mod motor;
mod mta6;
mod mtx;
mod mxt;
mod navigil;
mod navis;
mod naviset;
mod ndtpv6;
mod neos;
mod net;
mod niot;
mod noran;
mod nto;
mod nvs;
mod nyitech;
mod obddongle;
mod oigo;
mod oko;
mod omnicomm;
mod opengts;
mod orbcomm;
mod orion;
mod osmand;
mod outsafe;
mod owntracks;
mod pacifictrack;
mod pathaway;
mod piligrim;
mod plugin;
mod polte;
mod portman;
mod positrex;
mod pretrace;
mod pricol;
mod progress;
mod pst;
mod pt215;
mod pt3000;
mod pt502;
mod pt60;
mod pui;
mod r12w;
mod r16h;
mod racedynamics;
mod radar;
mod radshid;
mod ramac;
mod raveon;
mod recoda;
mod retranslator;
mod rftrack;
mod riti;
mod robotrack;
mod rst;
mod ruptela;
mod s168;
mod sabertek;
mod sanav;
mod sanul;
mod satsol;
mod sigfox;
mod siwi;
mod skypatrol;
mod smartcar;
mod smartsole;
mod smokey;
mod snapper;
mod solarpowered;
mod spot;
mod starcom;
mod starlink;
mod startek;
mod stb;
mod stl060;
mod suntech;
mod supermate;
mod svias;
mod swiftech;
mod t55;
mod t57;
mod t622iridium;
mod t800x;
mod taip;
mod techtlt;
mod techtocruz;
mod tek;
mod telemax;
mod telic;
mod teltonika;
mod teltonikairidium;
mod teratrack;
mod thinkpower;
mod thinkrace;
mod thuraya;
mod tk102;
mod tk103;
mod tlt2h;
mod tlv;
mod tmg;
mod topflytech;
mod topin;
mod totem;
mod tr20;
mod tr900;
mod trackbox;
mod trakmate;
mod tramigo;
mod transync;
mod trv;
mod tt8850;
mod ttnhttp;
mod tytan;
mod tzone;
mod ulbotech;
mod upro;
mod uux;
mod v680;
mod valtrack;
mod visiontek;
mod vlt;
mod vnet;
mod vt200;
mod vtfms;
mod watch;
mod wialon;
mod wli;
mod wondex;
mod wristband;
mod xexun;
mod xexun2;
mod xexun3;
mod xirgo;
mod xrb28;
mod xt013;
mod xt2400;
mod ywt;

pub fn all() -> Vec<Protocol> {
    vec![
        accent::protocol(),
        adm::protocol(),
        ais::protocol(),
        alematics::protocol(),
        anytrek::protocol(),
        apel::protocol(),
        aplicom::protocol(),
        appello::protocol(),
        aquila::protocol(),
        ardi01::protocol(),
        arknav::protocol(),
        arknavx8::protocol(),
        armoli::protocol(),
        arnavi::protocol(),
        astra::protocol(),
        at2000::protocol(),
        atrack::protocol(),
        auro::protocol(),
        austinnb::protocol(),
        autofon::protocol(),
        autograde::protocol(),
        autotrack::protocol(),
        avema::protocol(),
        avl301::protocol(),
        b2316::protocol(),
        bce::protocol(),
        blackkite::protocol(),
        blue::protocol(),
        r#box::protocol(),
        bstpl::protocol(),
        bws::protocol(),
        c2stek::protocol(),
        calamp::protocol(),
        carcell::protocol(),
        carscop::protocol(),
        cartrack::protocol(),
        castel::protocol(),
        cautela::protocol(),
        cellocator::protocol(),
        cguard::protocol(),
        cityeasy::protocol(),
        continental::protocol(),
        cradlepoint::protocol(),
        dingtek::protocol(),
        disha::protocol(),
        dmt::protocol(),
        dmthttp::protocol(),
        dolphin::protocol(),
        dragino::protocol(),
        dsf22::protocol(),
        dualcam::protocol(),
        dway::protocol(),
        easytrack::protocol(),
        eelink::protocol(),
        egts::protocol(),
        enfora::protocol(),
        ennfu::protocol(),
        envotech::protocol(),
        eseal::protocol(),
        esky::protocol(),
        extremtrac::protocol(),
        fifotrack::protocol(),
        fleetguide::protocol(),
        flespi::protocol(),
        flexapi::protocol(),
        flexcomm::protocol(),
        flexiblereport::protocol(),
        flextrack::protocol(),
        fox::protocol(),
        freedom::protocol(),
        freematics::protocol(),
        futureway::protocol(),
        g1rus::protocol(),
        galileo::protocol(),
        gator::protocol(),
        genx::protocol(),
        gl100::protocol(),
        gl200::protocol(),
        gl601::protocol(),
        globalsat::protocol(),
        globalstar::protocol(),
        gnx::protocol(),
        gosafe::protocol(),
        gotop::protocol(),
        gps056::protocol(),
        gps103::protocol(),
        gpsgate::protocol(),
        gpsmarker::protocol(),
        gpsmta::protocol(),
        granit::protocol(),
        gs100::protocol(),
        gt02::protocol(),
        gt06::protocol(),
        gt30::protocol(),
        h02::protocol(),
        haicom::protocol(),
        homtecs::protocol(),
        hoopo::protocol(),
        huasheng::protocol(),
        hunterpro::protocol(),
        hyn600::protocol(),
        idpl::protocol(),
        intellitrac::protocol(),
        iotm::protocol(),
        its::protocol(),
        ivt401::protocol(),
        jido::protocol(),
        jimiphoto::protocol(),
        jmak::protocol(),
        jpkorjar::protocol(),
        jt1078::protocol(),
        jt600::protocol(),
        jt808::protocol(),
        kenji::protocol(),
        khd::protocol(),
        l100::protocol(),
        laipac::protocol(),
        leafspy::protocol(),
        m2c::protocol(),
        m2m::protocol(),
        maestro::protocol(),
        manpower::protocol(),
        mavlink2::protocol(),
        maxpb::protocol(),
        megastek::protocol(),
        meiligao::protocol(),
        meitrack::protocol(),
        mictrack::protocol(),
        milesmate::protocol(),
        minifinder::protocol(),
        minifinder2::protocol(),
        mobilogix::protocol(),
        moovbox::protocol(),
        motor::protocol(),
        mta6::protocol(),
        mtx::protocol(),
        mxt::protocol(),
        navigil::protocol(),
        navis::protocol(),
        naviset::protocol(),
        ndtpv6::protocol(),
        neos::protocol(),
        net::protocol(),
        niot::protocol(),
        noran::protocol(),
        nto::protocol(),
        nvs::protocol(),
        nyitech::protocol(),
        obddongle::protocol(),
        oigo::protocol(),
        oko::protocol(),
        omnicomm::protocol(),
        opengts::protocol(),
        orbcomm::protocol(),
        orion::protocol(),
        osmand::protocol(),
        outsafe::protocol(),
        owntracks::protocol(),
        pacifictrack::protocol(),
        pathaway::protocol(),
        piligrim::protocol(),
        plugin::protocol(),
        polte::protocol(),
        portman::protocol(),
        positrex::protocol(),
        pretrace::protocol(),
        pricol::protocol(),
        progress::protocol(),
        pst::protocol(),
        pt215::protocol(),
        pt3000::protocol(),
        pt502::protocol(),
        pt60::protocol(),
        pui::protocol(),
        r12w::protocol(),
        r16h::protocol(),
        racedynamics::protocol(),
        radar::protocol(),
        radshid::protocol(),
        ramac::protocol(),
        raveon::protocol(),
        recoda::protocol(),
        retranslator::protocol(),
        rftrack::protocol(),
        riti::protocol(),
        robotrack::protocol(),
        rst::protocol(),
        ruptela::protocol(),
        s168::protocol(),
        sabertek::protocol(),
        sanav::protocol(),
        sanul::protocol(),
        satsol::protocol(),
        sigfox::protocol(),
        siwi::protocol(),
        skypatrol::protocol(),
        smartcar::protocol(),
        smartsole::protocol(),
        smokey::protocol(),
        snapper::protocol(),
        solarpowered::protocol(),
        spot::protocol(),
        starcom::protocol(),
        starlink::protocol(),
        startek::protocol(),
        stb::protocol(),
        stl060::protocol(),
        suntech::protocol(),
        supermate::protocol(),
        svias::protocol(),
        swiftech::protocol(),
        t55::protocol(),
        t57::protocol(),
        t622iridium::protocol(),
        t800x::protocol(),
        taip::protocol(),
        techtlt::protocol(),
        techtocruz::protocol(),
        tek::protocol(),
        telemax::protocol(),
        telic::protocol(),
        teltonika::protocol(),
        teltonikairidium::protocol(),
        teratrack::protocol(),
        thinkpower::protocol(),
        thinkrace::protocol(),
        thuraya::protocol(),
        tk102::protocol(),
        tk103::protocol(),
        tlt2h::protocol(),
        tlv::protocol(),
        tmg::protocol(),
        topflytech::protocol(),
        topin::protocol(),
        totem::protocol(),
        tr20::protocol(),
        tr900::protocol(),
        trackbox::protocol(),
        trakmate::protocol(),
        tramigo::protocol(),
        transync::protocol(),
        trv::protocol(),
        tt8850::protocol(),
        ttnhttp::protocol(),
        tytan::protocol(),
        tzone::protocol(),
        ulbotech::protocol(),
        upro::protocol(),
        uux::protocol(),
        v680::protocol(),
        valtrack::protocol(),
        visiontek::protocol(),
        vlt::protocol(),
        vnet::protocol(),
        vt200::protocol(),
        vtfms::protocol(),
        watch::protocol(),
        wialon::protocol(),
        wli::protocol(),
        wondex::protocol(),
        wristband::protocol(),
        xexun::protocol(),
        xexun2::protocol(),
        xexun3::protocol(),
        xirgo::protocol(),
        xrb28::protocol(),
        xt013::protocol(),
        xt2400::protocol(),
        ywt::protocol(),
    ]
}
