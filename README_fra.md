<!-- =============================================================================
EH3D-COMMON
Copyright (C) 2026 JuanenRac (Electro Hobby 3D) <electrohobby3d@gmail.com>
GPL-3.0-or-later - see LICENSE
============================================================================= -->

<p align="center">
  <img src="images/EH3D_BANNER.svg" alt="EH3D-COMMON banner" width="100%">
</p>

# 🧱 EH3D-COMMON

<p align="center"><a href="README.md">🇺🇸 English</a> | <a href="README_spa.md">🇪🇸 Español</a> | 🇫🇷 <b>Français</b> | <a href="README_ita.md">🇮🇹 Italiano</a> | <a href="README_deu.md">🇩🇪 Deutsch</a> | <a href="README_zho.md">🇨🇳 中文</a> | <a href="README_jpn.md">🇯🇵 日本語</a> | <a href="README_por.md">🇵🇹 Português</a></p>

### Le modèle de données partagé de l'EH3D Fabrication Suite : conteneur de projet, métadonnées, contrôles d'intégrité et télémétrie machine

<p align="center">
  <img src="https://img.shields.io/badge/License-GPL%203.0--or--later-blue.svg" alt="GPL 3.0 or later">
  <img src="https://img.shields.io/badge/Stack-Rust-DEA584.svg" alt="Rust">
  <img src="https://img.shields.io/badge/Languages-8-00E5FF.svg" alt="Languages">
  <img src="https://img.shields.io/badge/Version-0.5.7-0f6cbd.svg" alt="Version">
  <img src="https://img.shields.io/badge/Maturity-functional-2EA043.svg" alt="Maturity">
</p>

---

**Vérification d'honnêteté - ce qui tourne aujourd'hui :** une bibliothèque Rust avec le conteneur de projet (`.eh3dproj`), les métadonnées d'un projet, les contrôles d'intégrité SHA-256, les types de télémétrie machine et les couleurs de la suite, plus la base de firmware que chaque nœud ESP32 de la suite copie (95 fichiers et l'outil qui garde les copies identiques). 1594 tests tournent sur un ordinateur. Les programmes de perçage et de fraisage et l'interface moderne lisent leurs fichiers et dessinent leurs travaux avec les crates partagés ; rien ici n'a tourné sur une machine ni sur une carte.

---

> **État de la sûreté et de la sécurité :** cette bibliothèque n'est pas un système de sûreté et aucune machine n'a été pilotée avec elle. Le conteneur détecte un paquet endommagé ou modifié par accident, mais le paquet `.eh3dproj` n'est ni signé ni chiffré : il ne prouve pas qui a écrit un projet (le projet `.eh3d` de `eh3d-project` peut être signé, et ses branches chiffrées). Un paquet venant d'une autre personne est une entrée non fiable, ce qui explique que les noms, les tailles et le nombre d'entrées soient limités.

## 📋 En un coup d'œil

| | |
|---|---|
| Version | `0.5.7` |
| Maturité | Fonctionnel |
| Tests | 1594 |
| Pile technique | Rust (crate de bibliothèque) et C++17 (base de firmware) |
| Sur du matériel réel | Sans objet : une bibliothèque de données, rien ici ne parle à une machine ; la base de firmware n'a jamais tourné sur une carte |

**Aller à  :** [Présentation](#-présentation) · [Architecture](#-architecture) · [Démarrage rapide](#-démarrage-rapide) · [Tests](#-tests) · [Structure](#-structure-du-dépôt) · [Liés](#-projets-liés)

## 🚦 État du projet

Chaque ligne est une partie de ce dépôt et le feu dit où elle en est aujourd'hui. Elle est écrite d'après ce que le dépôt peut montrer (tests, compilations, exécutions), pas d'après ce qui est prévu.

🟢 Fait et vérifié · 🟡 Fonctionne, avec des limites connues · 🟠 À moitié fait ou pas encore vérifié · 🔴 Pas fait ou ne fonctionne pas

| Domaine | État | Ce que cela veut dire ici |
|---|---|---|
| Conteneur | 🟡 | `.eh3dproj` est un ZIP standard avec un enregistrement SHA-256 de chaque entrée ; il lit, écrit et refuse les entrées endommagées, modifiées, non listées ou dangereuses. Pour l'instant, seuls ses propres tests le lisent et l'écrivent. |
| Métadonnées | 🟡 | Les métadonnées d'un projet (unités, zéro, couches, outils, parcours, repères) sont validées et portent une version de format sémantique ; il n'y a pas encore de migration, car 1.0.0 est le premier format. |
| Télémétrie et thème | 🟡 | Axes, broche, états de la machine, codes d'alarme GRBL avec leur gravité et couleurs de la suite avec contrôle du contraste, le tout testé. |
| Tests | 🟡 | 1594 tests réussissent (`cargo test --workspace`) : 26 dans les modules et 35 sur le conteneur du crate principal, et 1533 dans les trente-deux crates partagés. |
| Sécurité | 🟡 | Les noms dangereux, les entrées trop grosses ou trop nombreuses et toute entrée modifiée sont refusés ; le paquet n'est ni signé ni chiffré et n'a pas eu de revue indépendante. |
| Base de firmware | 🟠 | 95 fichiers gardés identiques par `tools/sync_firmware_base.py` : 50 partagés par les nœuds ESP32 EH3D-NODE-BUNGARD et EH3D-NODE-BUNGARD-AUX (48 d'entre eux par les deux, et 33 aussi par EH3D-NODE-PNP-HEAD et EH3D-NODE-PNP-FEEDER ; testés seulement sur ordinateur, par les tests hôte de ces deux nœuds) et 45 partagés par les deux écrans tactiles EH3D-NODE-BUNGARD-HMI et EH3D-NODE-HMI-GUI ; jamais exécutée sur une carte. |
| Utilisation par d'autres programmes | 🟡 | Les crates du workspace sont utilisés par des programmes de la suite (par chemin, les dépôts côte à côte) ; le tableau sous l'introduction dit lesquels. |
| Documentation | 🟡 | README en huit langues, la description du format et le guide de la base de firmware ; la CI les compare au manifeste et au journal des modifications. |

## 🎯 Présentation

* Le **conteneur de projet** : un paquet `.eh3dproj` est une archive ZIP standard avec `project.json`, `integrity.json` et les dossiers `layers/`, `toolpaths/` et `vision/`. L'écriture est déterministe (le même contenu donne les mêmes octets) et passe par un fichier temporaire.
* Les **métadonnées** d'un projet : nom, identité, unités, zéro de la pièce, couches, outils, parcours et repères, avec une version de format sémantique (aujourd'hui 1.0.0). Une version majeure plus récente est refusée plutôt que comprise à moitié ; une plus ancienne exige une migration enregistrée, et il n'en existe pas encore.
* L'**enregistrement d'intégrité** : le SHA-256 et la taille de chaque entrée. Un paquet dont une entrée a changé, manque ou n'est pas listée ne s'ouvre pas.
* Les **limites** : les noms d'entrée qui pourraient sortir du dossier du paquet sont refusés, tout comme les entrées trop grosses ou trop nombreuses.
* Les **types de télémétrie** : axes, broche, états de la machine lus dans les mots d'état, et les neuf codes d'alarme GRBL avec leur gravité (avertissement ou critique ; un code inconnu compte comme critique).
* Le **texte de compilation** : quelle compilation d'un programme tourne (dépôt, version, commit et type), sous forme d'un petit JSON que le binaire porte, avec un lecteur strict et les codes `EH3D-BUILD-001` à `EH3D-BUILD-008` ([docs/BUILD.md](docs/BUILD.md)).
* Le **thème** : les couleurs de la suite, avec un contrôle de contraste WCAG que les tests appliquent à chaque couleur de texte et d'état.
* La **base de firmware des nœuds** (`firmware_base/`, avec `tools/sync_firmware_base.py`) : la partie du firmware des nœuds ESP32 que partage chaque nœud EH3D - le document de réglages, le réseau, le serveur du panneau, utilisateurs et sessions, la mise à jour avec retour arrière, le journal, l'autoprotection et les tests qui vont avec - écrite une fois avec le nom du projet en marqueurs. Chaque nœud garde sa propre copie et se compile seul ; l'outil écrit la base dans chaque nœud et signale quand une copie a dérivé.
* Les **crates partagés** du workspace : `eh3d-view` (le travail sur la table, onze thèmes, les mots de l'interface en huit langues), `eh3d-archive` (travaux en archives ZIP), `eh3d-bungard-formats` (les fichiers Excellon, HP-GL, tables d'outils et configuration, les contours Gerber et DXF), `eh3d-controller` (l'interface des contrôleurs de machine, GRBL, Marlin et Klipper, dont la plus grande course peut être lue, et les machines simulées sur lesquelles on les essaie, avec un câble qui abîme les messages selon une graine), `eh3d-filedialog` (les fenêtres Ouvrir et Enregistrer) et `eh3d-fleet` (les machines et stations du serveur) et `eh3d-serverclient` (le client unique du serveur : connexion et renouvellement, les erreurs par code en huit langues, les nouvelles tentatives, l'état du lien, une file pour les requêtes qui attendent pendant que le serveur est absent, le cache du contrat qui repère les routes retirées, les mesures du lien, les en-têtes et les corps en octets avec la règle de l'étiquette du magasin de projets (`ETag`, `If-Match`, les refus 428 et 412) et une recherche mDNS facultative, désactivée par défaut ; le panneau de ses réglages, la liste des sessions et l'indicateur du lien sont dans `eh3d-view`), et `eh3d-dock` (le cadre des fenêtres professionnelles : panneaux qui s'ancrent, flottent, se replient et se verrouillent, espaces de travail nommés, une barre de menus déclarée comme données et des raccourcis clavier, en huit langues ; le dessin avec egui est la fonctionnalité `gui` ; guide dans [docs/DOCKING.md](docs/DOCKING.md)). Les trois kits (`eh3d-i18n`, `eh3d-gui-kit` et `eh3d-cli-kit` : les huit langues, l'échafaudage d'une fenêtre et celui d'une commande ; guide dans [docs/KITS.md](docs/KITS.md)) réunissent ce que plusieurs programmes copiaient chacun. Les trois catalogues (`eh3d-tools`, `eh3d-packages` et `eh3d-profiles` : les outils de coupe, les boîtiers des composants et les profils des fabricants ; vides tant que le propriétaire n'importe pas un fichier ; guide dans [docs/CATALOGS.md](docs/CATALOGS.md)) réunissent ce que chaque programme gardait dans une table à lui. Avec lui, un programme de la famille PHOENIX met sa couleur sur les accents de sa fenêtre et garde ses projets récents dans le dossier de l'utilisateur. `eh3d-gpucanvas` est un canevas 2D sur la carte graphique (wgpu ; natif, et WebGL2 ou WebGPU dans un navigateur) pour les dessins des programmes, avec dessin sans fenêtre et mesure des temps par image ; guide dans [docs/GPUCANVAS.md](docs/GPUCANVAS.md). `eh3d-update-notice` signale à un programme qu'une nouvelle version est publiée : il est désactivé tant que la personne ne l'active pas, vérifie l'enregistrement signé de la publication, ne télécharge et n'installe rien et n'envoie rien sur la personne ; guide dans [docs/UPDATE_NOTICE.md](docs/UPDATE_NOTICE.md).
* **Les vues standard de la machine :** `eh3d_view::views` dessine la table et le volume de la machine vus de dessus (un vrai plan : X vers la droite, Y vers le haut, la hauteur ne déplace pas le point), de face (X vers la droite, Z vers le haut), de côté (Y vers la droite, Z vers le haut) et dans la vue isométrique habituelle, toutes avec la même échelle sur les deux axes de l'écran, et ajuste chacune à une boîte de la machine dans une zone de pixels avec une marge. La projection d'`Iso` ne change pas.
* **La hauteur de la table et le nœud de la tête de perçage :** `eh3d-levelling` garde la carte des hauteurs de la table d'une machine (une grille de points mesurés, la surface entre eux par interpolation, l'inclinaison et l'écart, la correction du Z d'un travail et une forme texte pour conserver la carte), et `eh3d-aux` est le client d'EH3D-NODE-BUNGARD-AUX (son état, sa mesure de la table, sa caméra en MJPEG, les requêtes avec le jeton et un petit client HTTP).

## 🧩 Rôle dans EH3D

EH3D-COMMON est la base de la suite. Chaque programme prend les crates de son workspace dont il a besoin (tableau ci-dessous). Il y a deux formats de projet : le paquet `.eh3dproj` et le projet `.eh3d` avec une branche par programme (`eh3d-project`). La base du firmware des nœuds vit aussi ici, et les nœuds EH3D en portent une copie.

| Crate (`eh3d-`) | Utilisé par (`EH3D-`) |
|---|---|
| archive | BUNGARD-GUI, DRILLPRO |
| attachpanel | PHOENIX-3DP, PHOENIX-CAD, PHOENIX-CNC, PHOENIX-LASER, PHOENIX-PCB, PHOENIX-PNP |
| auxnode | BUNGARD-GUI |
| cli-kit | COMPONENT-INTELLIGENCE, DESIGN-EXPLORER, DESIGN-HISTORY, DESIGN-VERIFIER, LAB-BRIDGE, MANUFACTURING-PROFILE, PROJECT-PASSPORT, THERMAL-LAB, VALIDATION-LAB |
| container | DESIGN-HISTORY, PHOENIX-3DP, PHOENIX-CAD, PHOENIX-CNC, PHOENIX-LASER, PHOENIX-PCB, PHOENIX-PNP, SERVER, SUITE-LAUNCHER |
| controller | AUTOLEVEL, PHOENIX-CNC, SERVER |
| corpus | AUTOLEVEL, CORE-LIBS, GERBERVIEWER, ISOCAM, STENCILCAM |
| diagnostic | PHOENIX-PCB, SERVER |
| dock | PHOENIX-3DP, PHOENIX-CAD, PHOENIX-CNC, PHOENIX-LASER, PHOENIX-PCB, PHOENIX-PNP |
| filedialog | PHOENIX-CNC, PHOENIX-PCB |
| fleet | BUNGARD-GUI, DRILLPRO, SERVER |
| formats | BUNGARD-GUI, CORE-LIBS, DRILLPRO, ISOCAM, ROUTEPRO |
| gpucanvas | PHOENIX-PCB |
| gui-kit | AUTOLEVEL, CAM-DEBUGGER, GERBERVIEWER, ISOCAM, STENCILCAM |
| i18n | AUTOLEVEL, BUNGARD-GUI, CAM-DEBUGGER, COMPONENT-INTELLIGENCE, DESIGN-EXPLORER, DESIGN-HISTORY, DESIGN-VERIFIER, GERBERVIEWER, ISOCAM, PHOENIX-3DP, PHOENIX-CAD, PHOENIX-CNC, PHOENIX-LASER, PHOENIX-PNP, PROJECT-PASSPORT, STENCILCAM, THERMAL-LAB, TOOL-MANAGER, VALIDATION-LAB |
| image | PHOENIX-LASER, VISION-STUDIO |
| inspect | BUNGARD-GUI, SERVER |
| levelling | AUTOLEVEL, BUNGARD-GUI, DRILLPRO, PHOENIX-CNC, ROUTEPRO |
| materials | BUNGARD-GUI, PHOENIX-CNC, PHOENIX-LASER, PHOENIX-PCB, SERVER, THERMAL-LAB, TOOL-MANAGER |
| printers, printmaterials | PHOENIX-3DP |
| project | AUTOLEVEL, CAM-DEBUGGER, DESIGN-HISTORY, DRILLPRO, GERBERVIEWER, ISOCAM, PHOENIX-3DP, PHOENIX-CAD, PHOENIX-CNC, PHOENIX-LASER, PHOENIX-PCB, PHOENIX-PNP, PROJECT-PASSPORT, ROUTEPRO, SERVER, STENCILCAM, SUITE-LAUNCHER |
| safepath | COMPONENT-INTELLIGENCE, DESIGN-EXPLORER, DESIGN-HISTORY, DESIGN-VERIFIER, MANUFACTURING-PROFILE, PROJECT-PASSPORT, THERMAL-LAB, VALIDATION-LAB |
| serverclient | AUTOLEVEL, BUNGARD-GUI, CAM-DEBUGGER, DRILLPRO, ISOCAM, PHOENIX-3DP, PHOENIX-CAD, PHOENIX-CNC, PHOENIX-LASER, PHOENIX-PCB, PHOENIX-PNP, STENCILCAM, TOOL-MANAGER, VISION-STUDIO, WATCH |
| summary | DRILLPRO, PHOENIX-CNC, ROUTEPRO, SERVER |
| tools | TOOL-MANAGER |
| updatenotice | BUNGARD-GUI, ISOCAM, PHOENIX-3DP, PHOENIX-CAD, PHOENIX-CNC, PHOENIX-LASER, PHOENIX-PNP, STENCILCAM |
| view | BUNGARD-GUI, DRILLPRO, PHOENIX-3DP, PHOENIX-CAD, PHOENIX-CNC, PHOENIX-LASER, PHOENIX-PCB, PHOENIX-PNP, VISION-STUDIO |

## 🏛️ Architecture

<p align="center">
  <img src="images/architecture.svg" alt="Architecture de EH3D-COMMON : qui l'utilise, ce qu'il contient et de quoi il dépend" width="100%">
</p>

Comment les parties de ce dépôt s'articulent : qui l'utilise, ce qu'il contient et de quoi il dépend. L'image est dessinée à partir de `docs/architecture.json` et vérifiée par rapport au code.

## ✨ Fonctionnalités

* **Écriture déterministe et atomique :** le même projet donne toujours les mêmes octets et le fichier passe par un fichier temporaire, donc une écriture ratée ne laisse pas de paquet à moitié écrit.
* **Tout est contrôlé à la lecture :** d'abord les noms, le nombre et les tailles, puis l'enregistrement d'intégrité contre chaque entrée, puis les métadonnées ; le premier problème arrête la lecture avec une erreur typée.
* **Un format que tout outil ouvre :** ZIP simple (deflate seulement) et JSON simple, lisibles sans ce crate ; `docs/FORMAT.md` est le contrat écrit.
* **Les lecteurs restent compatibles :** la même version majeure est lue en ignorant ce qu'elle ne connaît pas ; une version majeure plus récente est refusée.
* **Des codes d'alarme jamais perdus :** un code que ce crate ne connaît pas est conservé comme `Unknown(n)` et traité comme critique.
* **Une base de firmware pour tous les nœuds :** on la modifie là où le besoin est apparu, on fait `import`, on fait `sync` dans les autres, et le `check` de la CI signale une copie qui a dérivé.
* **L'analyseur de qualité et l'anneau de LED de la tête :** `eh3d-inspect` juge une photo de la caméra de la tête de perçage (trous présents, ronds, à la bonne taille et à leur place ; canaux fraisés aussi larges que l'outil, réguliers et sans pincement ; une photo assez bonne pour juger) avec un profil de tolérances, et dit valide, non valide ou non évaluable. D'usine, ce qui n'a pas pu être jugé compte comme non valide ; `fail_on_unknown: false` dans le profil fait répondre « non évaluable ». `eh3d-aux` allume et éteint aussi l'anneau de LED de la caméra, montre en couleur comment un contrôle s'est passé, prend une photo et donne le profil au serveur.
* **Le diagnostic et le conteneur des nouveaux formats :** `eh3d-diagnostic` est le constat commun de tout lecteur (un code stable, une gravité, un message, où cela s'est produit, une forme JSON et une forme expurgée). `eh3d-container` contient ce que partagent tous les conteneurs de projet : les paramètres d'un format, l'enregistrement d'intégrité, le JSON canonique, la politique stricte de noms et de ZIP avec les codes `EH3D-PKG-001` à `EH3D-PKG-033`, un lecteur en flux borné, un écrivain déterministe en flux et le remplacement atomique de la cible (réessayé un instant si un autre programme tient le fichier sous Windows). Le code `.eh3dproj` 1.0.0 de ce crate ne change pas. Le dossier `crates/auxnode` est le paquet `eh3d-aux`.
* **Le conteneur de projet à branches (`eh3d-project`) :** un fichier `.eh3d` avec une branche par programme (`pcb/`, `cad/`, `3dp/`, `laser/`, `cnc/`, ...), `common/` avec des métadonnées facultatives, `docs/` pour la documentation dans les huit langues et `manufacturing/`, qui contient un paquet `.eh3dproj` 1.0.0 et le restitue octet pour octet. Chaque programme n'écrit que sa propre branche et les octets des autres ne changent jamais ; une branche dérivée d'une autre est repérée quand sa source a changé ; une branche inconnue est conservée telle quelle. Les codes `EH3D-PKG-015` à `EH3D-PKG-033` lui appartiennent. Les branches et le projet entier peuvent être signés avec Ed25519 (`ed25519-dalek`) : les clés sont des fichiers hors du projet, jamais affichées ni enregistrées dedans, et l'ouverture indique pour chaque signature si elle est présente et valide, absente ou non valide. Le scellé a ses enregistrements et ses contrôles ; une branche peut être chiffrée avec un mot de passe (Argon2id et XChaCha20-Poly1305, aucune nouvelle crate ; les noms et tailles de ses fichiers restent visibles ; voir `docs/adr/0005-eh3d-branch-encryption.md`). Ce que chaque programme fait de sa branche (enregistrer, ouvrir, importer avec un rapport, prendre dans une autre branche, avis de données périmées) est partagé dans le module `appbranch`. Le format est dans `docs/FORMAT_EH3D.md`, et la commande `eh3d-project info|verify|extract-branch|keygen|protect-key|sign|sign-request|encrypt-branch|decrypt-branch` regarde dans un fichier. Les programmes qui fabriquent quelque chose à partir du travail (visionneuse, pochoirs, isolation, perçage, détourage) le lisent et gardent leur résultat avec le module `manufacturing`, et les fenêtres partagent ce qu'elles montrent avant d'écrire (`suiteview`, avec ses textes dans les huit langues dans `suitetext`). L'enregistrement ne recompresse pas ce qui n'a pas changé (pièces jointes comprises) et vérifie chaque entrée du nouveau fichier avant qu'il remplace l'ancien. L’écriture sur un projet qu’un autre programme a enregistré depuis sa lecture est refusée (`EH3D-PKG-025`), une signature n’est remplacée qu’avec l’accord de la personne (`EH3D-PKG-026`), une clé secrète peut être protégée par un mot de passe (Argon2id et XChaCha20-Poly1305) et seul le chemin de la clé utilisée est mémorisé (`docs/adr/0004-eh3d-safe-writes-and-keys.md`).
* **Pièces jointes d'un projet :** tout fichier (fiches techniques, manuels, documents bureautiques, projets et plans, vidéo, son ou autre) peut voyager dans le `.eh3d`, enregistré une seule fois et lié aux composants de la conception qui l'utilisent (repère, valeur ou référence fabricant), ou seulement sous forme de lien avec son adresse et son empreinte. Les programmes, scripts, documents avec macros, archives compressées et pages pouvant exécuter du code sont marqués dangereux et ne sont extraits qu'avec l'accord d'une personne ; rien n'est exécuté ni téléchargé. Jusqu'à 1 Go par pièce jointe (réglable), 4 Go pour le projet. Commandes `eh3d-project attach`, `attachments`, `extract-attachment` et `detach` ; le format est décrit dans `docs/FORMAT_EH3D.md` et `docs/adr/0003-eh3d-attachments.md`. Un programme les affiche avec le panneau « Pièces jointes » ci-dessous dès qu’il l’intègre.
* **Le lecteur d'images :** `eh3d-image` lit les fichiers PGM et PNG en niveaux de gris (gris, couleur, palette ou transparent, 8 ou 16 bits, la transparence comptant comme du blanc) avec des limites de taille pour qu'un fichier hostile ne puisse pas demander des gigaoctets, met une image à l'échelle avec un filtre en boîte et y dessine des disques. La gravure laser et la recherche de repères l'utilisent au lieu d'une copie chacune.
* **La vérification avant le départ d'un travail :** `eh3d-summary` suit sur le papier les pas exacts d'un plan (le bit de pas et le bit de direction de chaque axe, les fins de course qui avalent ce qui va au-delà) pour savoir jusqu'où va chaque axe et combien de temps dure le travail, trouve le plan qui sort de la course de la machine avant qu'un moteur tourne, fait les contrôles de vraisemblance du travail (une mauvaise unité, un travail plus grand que la table ou loin de son coin, une échelle différente de 1) avec des seuils venant du réglage de la machine, et dit tout cela dans les huit langues. Le programme de perçage, celui de fraisage, l'interface moderne et le serveur montrent le même résumé.
* **La base de données des matériaux de carte :** `eh3d-materials` contient des stratifiés, des préimprégnés, du flex, des âmes métalliques et des cartes en PTFE avec les valeurs que publie chaque fabricant (chaque fiche nomme sa fiche technique, et une valeur que la fiche ne donne pas reste vide), les vérifie au chargement (identifiants uniques, Dk, Df, Tg et Td crédibles), répond par identifiant, fabricant, type et Tg, Dk et Df minimaux, interpole Dk et Df entre les fréquences publiées sans jamais extrapoler, donne la petite vue dont le programme de la machine a besoin et classe les documents de référence selon ce qu'ils servent (une CNC qui perce et fraise des cartes, ou l'outil de conception). Une température de transition vitreuse que la fiche ne donne que comme borne (« supérieure à 280 C ») est gardée à part des valeurs mesurées. La même crate a une seconde famille pour les matériaux que travaille une fraiseuse CNC ou un laser (55 bois, plastiques, métaux, matériaux de carte, papier, cuir, tissu, caoutchouc, mousse et verre, avec leur nom en huit langues) : elle dit ce qu'un laser peut faire de chacun et pourquoi pas (le PVC, l'ABS, le polycarbonate, le vinyle, la fibre de carbone et les semblables sont refusés avec le danger qui est derrière) et donne des points de départ pour une fraiseuse et un laser, interpolés entre des points connus, jamais extrapolés et jamais marqués comme vérifiés ; le guide est [docs/MACHINING.md](docs/MACHINING.md). Ses erreurs ont les codes `EH3D-MAT-001` à `EH3D-MAT-015`.
* **La base de données des matériaux d'impression 3D :** `eh3d-printmaterials` contient des filaments FDM et des résines photopolymères (SLA, DLP, LCD, MSLA) avec les valeurs que publie chaque fabricant (chaque enregistrement nomme sa source, indique qu'il n'a pas été essayé sur une machine et ne porte aucun prix), les vérifie au chargement, répond par matériau, buse, plateau, charge et imprimante, donne le poids d'un mètre, le séchage et la buse durcie qu'il faut à un filament, ainsi que l'exposition d'une résine pour une imprimante et une hauteur de couche, interpolée entre des points connus et jamais extrapolée, avec ses avertissements en huit langues. Sa base de départ d'environ 475 filaments vient en partie d'une base de données ouverte sous licence MIT (l'avis est dans le crate). Ses erreurs ont les codes `EH3D-PMAT-001` à `EH3D-PMAT-009` ; le guide est [docs/FILAMENTS.md](docs/FILAMENTS.md).
* **Le catalogue des imprimantes 3D :** `eh3d-printers` contient, pour chaque modèle, le volume d'impression, les buses, s'il est fermé, les températures maximales, le système multicouleur, la famille du programme qui lui parlerait et les fichiers acceptés, chaque donnée avec la page publique du fabricant et aucune essayée sur une machine (pour l'instant les Bambu Lab A1, P1P et P1S, trois modèles Creality et deux Artillery ; chaque page indique les chiffres lus sur elle et ceux qui restent à vérifier, et la vitesse, l'accélération et le débit maximaux quand le fabricant les publie). Il propose des filaments de départ tirés de la base des matériaux, avec les raisons contre ceux que la machine ne peut pas imprimer, et des procédés calculés à partir de la buse, en huit langues ; le guide est [docs/PRINTERS.md](docs/PRINTERS.md).
* **La visionneuse de pièces jointes :** `eh3d-viewer` affiche dans un programme les fiches techniques, les manuels et les autres fichiers d’un projet : les pages PDF avec zoom et recherche (PDFium sans moteur de scripts, à une version et un SHA-256 fixés, chargé uniquement depuis le dossier du programme), les images, le texte, Markdown et le texte et les tableaux des documents bureautiques. Les programmes, les scripts, les fichiers avec macros et les archives affichent un avertissement et demandent confirmation avant que quoi que ce soit ne quitte le programme ; un programme ou un script n’est jamais lancé. Le panneau est la fonctionnalité `gui`, les textes sont en huit langues et les programmes l’affichent dans le panneau des pièces jointes décrit ci-dessous ; le guide est [docs/VIEWER.md](docs/VIEWER.md).
* **Une seule classification des fichiers et le panneau « Pièces jointes » :** `eh3d-filekind` est le seul endroit qui dit ce qu’est un fichier joint, s’il est dangereux et quel nom il peut porter sur un disque ; les programmes, les scripts, les fichiers avec macros, les archives compressées, HTML, SVG **et les types que la suite ne connaît pas** demandent une confirmation avant d’être extraits ou ouverts. `eh3d-attachpanel` est le panneau qu’un programme PHOENIX monte en quelques lignes : la liste du projet, joindre un fichier ou un lien, lier à un composant, extraire et retirer après une question, et la visionneuse à côté, en huit langues ; un fichier de réglages contenant le jeton du serveur n’est pas mis dans un projet. Le guide est [docs/ATTACHMENTS_PANEL.md](docs/ATTACHMENTS_PANEL.md). Le panneau prend ses limites dans le fichier de réglages du programme (`attachments.max_mb`, `viewer.max_*_mb`), reçoit les fichiers déposés sur lui et calcule le SHA-256 d’un gros fichier sans figer la fenêtre.
* **Huit langues :** les mots de l'interface partagée (`eh3d-view`) existent en anglais, espagnol, italien, allemand, français, portugais (du Portugal), chinois et japonais. Le code `pt-br` est lu comme du portugais et `fr-ca` comme du français ; le code de toute autre langue est inconnu et le programme garde la langue qu'il avait.

## 🔒 Sécurité et protection

Le conteneur lit des fichiers que d'autres personnes peuvent envoyer ; chaque contrôle ci-dessous est donc une défense contre un paquet hostile ou endommagé, et chacun a son test.

| Menace | Défense |
|---|---|
| Un nom qui sort du dossier du paquet (`../x`, `/etc/x`, `C:\x`) | `check_entry_name` refuse un nom vide, absolu ou trop long (plus de 240 octets), une barre oblique inverse, un deux-points, un caractère de contrôle et toute partie vide, `.` ou `..`, à l'écriture et de nouveau pour chaque nom trouvé dans un ZIP |
| Une bombe zip ou un paquet avec un nombre énorme d'entrées | au plus 10 000 entrées, 256 Mio par entrée et 1 Gio au total ; la lecture d'une entrée s'arrête un octet au-delà de sa limite |
| Une entrée modifiée en route (par accident ou exprès) | le SHA-256 et la taille de chaque entrée sont comparés à `integrity.json` ; une entrée différente, absente ou non listée fait refuser tout le paquet |
| Deux entrées de même nom | refusées comme doublon à la lecture, et une entrée remplacée à l'écriture ne garde qu'une copie |
| Un paquet d'un programme plus récent | une version majeure de format plus récente est refusée plutôt que comprise à moitié |
| Métadonnées incohérentes (nom vide, id d'outil répété, NaN, diamètre négatif, une couche hors de `layers/`) | `validate` s'exécute avant l'écriture et après la lecture ; un projet invalide ne peut pas être écrit |
| Aucun code unsafe | le crate est `#![forbid(unsafe_code)]` |

**Ce qui n'est pas défendu :** le paquet `.eh3dproj` n'est ni signé ni chiffré. Qui peut réécrire les entrées peut aussi réécrire l'enregistrement d'intégrité : il détecte les dégâts et les accidents, pas un auteur. La bibliothèque n'a pas eu de revue indépendante. Signale une vulnérabilité en privé (voir [SECURITY.md](SECURITY.md)).

## 🔌 Interfaces

| Interface | Ce que c'est | Où |
|---|---|---|
| API Rust | `Package` (`new`, `add_entry`, `entry`, `entry_names`, `integrity`, `write`, `write_to_path`, `to_bytes`, `read`, `read_from_path`), `ProjectMetadata` (`new`, `validate`, `to_json`, `read_metadata`), les types de télémétrie et `theme`, `build` | `src/` |
| Format de fichier | `.eh3dproj` : un ZIP avec `project.json`, `integrity.json` et les dossiers de données `layers/`, `toolpaths/` et `vision/` | [docs/FORMAT.md](docs/FORMAT.md) |
| Erreurs | un seul enum `Error` : `Io`, `Json`, `Zip`, `UnsupportedFormat`, `MissingEntry`, `Integrity`, `UnsafePath`, `DuplicateEntry`, `TooLarge`, `InvalidMetadata` | `src/error.rs` |
| Outil de la base de firmware | `python tools/sync_firmware_base.py check`, `sync`, `import <nœud>` et `status` | [docs/FIRMWARE_BASE.md](docs/FIRMWARE_BASE.md) |
| Ligne de commande | `eh3d-project`, lancé avec `cargo run -p eh3d-project -- --help` | [docs/FORMAT_EH3D.md](docs/FORMAT_EH3D.md) |

Ce dépôt n'a pas de serveur ; le client d'un serveur est `crates/serverclient`. Son programme en ligne de commande, `eh3d-project`, n'ouvre aucune connexion réseau. Voici ses commandes pour les branches de fabrication et les paquets pour une usine (aucune n'a été essayée avec une usine réelle ; `--help` affiche toutes les commandes) :

| Commande | Ce qu'elle fait |
|---|---|
| `new FILE --name NAME [--units UNITS]` | Crée un projet `.eh3d`. Les unités sont `millimetres` sauf indication contraire. |
| `fabrication create FILE BRANCH DIR [--replace]` | Crée une branche de fabrication à partir d'un dossier organisé comme la branche. `BRANCH` est l'une de `code`, `firmware`, `assembly`, `test`, `production`, `product` ; `production` reçoit `lots/<lot>/...`. `--replace` est nécessaire pour écrire par-dessus une branche, ou un lot au contenu différent. Les liens, les clés privées, les fichiers `.env` et ceux qui contiennent un mot de passe ou un jeton sont refusés, avec le nom du fichier et la raison ; sous `src/` de `code`, la gestion de versions, les sorties de compilation et les dossiers de dépendances sont laissés de côté et signalés. Dans un fichier contenant des octets nuls (une image de micrologiciel), une clé PEM ne compte que comme bloc complet (en-tête, corps base64 et ligne `END`) ; les en-têtes qu'une bibliothèque TLS porte en texte sont donc acceptés. |
| `fabrication list FILE [--json]` | Liste les branches de fabrication du projet : nombre de fichiers, chiffrée ou non, inventaire et lots. |
| `fabrication validate FILE` | Vérifie le projet et ces branches et se termine par `VALIDATE=PASS` ou `VALIDATE=FAIL` (code de sortie 2). Une branche chiffrée n'est pas examinée. |
| `profiles [NAME]` | Affiche en JSON les profils d'exportation (`pcb-fab`, `assembly`, `ems`, `developer`, `return`), à modifier puis à redonner avec `--profile-file`. |
| `export FILE OUT (--profile NAME \| --profile-file FILE)` | Écrit un nouveau fichier pour une usine, un fournisseur ou un développeur, signé avec `--key KEYFILE` ; la source ne change pas et aucun fichier n'est remplacé. Sans `--yes`, elle liste seulement ce qui sortirait. `--include` et `--exclude` changent les branches ; `code`, `cad` et les dossiers `origin/` ne sortent qu'avec `--mark`, sauf avec `developer`. `--revision` et `--created` sont notés dans `common/release.json`, et `--sign-branches` signe à nouveau les branches qui ont perdu leur signature en route. Elle refuse une source qui ne se vérifie pas, les clés privées, les fichiers `.env` et ceux qui contiennent un mot de passe ou un jeton (en nommant le fichier et la raison), les images de firmware sans leur inventaire et les données personnelles dans `production`, et avertit des licences copyleft ou inconnues. |
| `sign-request REQUEST --key KEYFILE [--source FILE] [--out FILE] [--password-stdin] [--yes]` | Signe, sur l'ordinateur du propriétaire, le paquet préparé par un serveur (la réponse de `export/prepare`) : la clé secrète ne quitte jamais l'ordinateur. Seul l'enregistrement d'un paquet est signé, et seulement avec la clé pour laquelle la demande a été faite. Sans `--yes`, la commande montre seulement ce qui serait signé (code 3). La réponse pour `export/sign` va sur la sortie standard ou dans `--out`. Voir [docs/SIGN_REQUEST.md](docs/SIGN_REQUEST.md). |
| `import-results FILE RESULTS [--pubkey KEY.pub]... [--accept-unsigned] [--replace] [--yes]` | Intègre dans `production` les lots d'un paquet `return` du même projet, octet pour octet. Sans `--yes`, elle montre seulement les signatures, les unités et les notes. Les résultats sont refusés sauf si la signature du fichier, ou celle de chaque lot, se vérifie avec une clé de `--pubkey` ; `--accept-unsigned` les intègre quand même et le dit. Un lot déjà présent avec un autre contenu exige `--replace` ; les noms de personnes, les adresses électroniques et les numéros de téléphone sont refusés. La signature du projet est retirée : il faut le signer à nouveau. |

```text
eh3d-project new product.eh3d --name "My product"
eh3d-project fabrication create product.eh3d code code/
eh3d-project fabrication list product.eh3d
eh3d-project export product.eh3d factory.eh3d --profile ems
eh3d-project export product.eh3d factory.eh3d --profile ems --key owner.key --yes
eh3d-project import-results product.eh3d return.eh3d --pubkey factory.pub --yes
```

Codes de sortie : 0 fait, 1 échec, 2 mauvaise utilisation ou vérification non réussie, 3 il manque un accord (`--yes`, `--replace`). Une signature qui ne se vérifie pas est refusée, mais un fichier sans signature, ou signé avec une clé non fournie, est accepté : lisez les lignes des signatures. Une note est un texte libre et aucun contrôle n'y trouve tous les noms, lisez donc les notes.

## ⚙️ Configuration

La bibliothèque n'a pas de fichier de configuration : ses limites sont des constantes du code, listées ici pour qu'on sache ce qu'un paquet peut contenir. La version du format fait partie du fichier, ce n'est pas un réglage.

| Valeur | Limite | Où |
|---|---|---|
| Entrées dans un paquet | de 1 à 10 000 | `MAX_ENTRIES` dans `src/container.rs` |
| Taille d'une entrée | jusqu'à 256 Mio (268 435 456 octets) | `MAX_ENTRY_BYTES` |
| Taille de toutes les entrées ensemble | jusqu'à 1 Gio | `MAX_TOTAL_BYTES` |
| Longueur d'un nom d'entrée | de 1 à 240 octets | `check_entry_name` |
| Dossiers de données | seulement `layers/`, `toolpaths/`, `vision/` | `DATA_FOLDERS` dans `src/project.rs` |
| Version du format | 1.0.0 (la même version majeure est lue, une plus récente est refusée) | `FORMAT_VERSION` |
| Diamètre d'outil | fini et supérieur à 0 | `ProjectMetadata::validate` |

La base de firmware a son propre document de réglages (`node_settings.hpp`, `config_common.hpp`) ; ses valeurs appartiennent à chaque nœud et sont décrites dans le README d'EH3D-NODE-BUNGARD.

## 🚀 Démarrage rapide

Il faut une chaîne d'outils Rust stable (1.89 ou plus récente).

```rust
use eh3d_common::{Package, ProjectMetadata};

fn main() -> eh3d_common::Result<()> {
    let mut package = Package::new(ProjectMetadata::new("Test board"));
    package.add_entry("layers/top.gbr", b"G04 test*".to_vec())?;
    package.write_to_path(std::path::Path::new("board.eh3dproj"))?;
    let again = Package::read_from_path(std::path::Path::new("board.eh3dproj"))?;   // contrôle chaque entrée
    println!("{} data entries", again.entry_names().count());
    Ok(())
}
```

```bash
cargo build --release
cargo test
cargo clippy --all-targets -- -D warnings
cargo fmt --check
python -I tools/ci_validate.py
python -I tools/sync_firmware_base.py check
```

## 🧪 Tests

La suite compte 1594 tests (`cargo test --workspace`, exécutés sous Windows et Linux dans la CI) : 26 dans les modules (les métadonnées et leur validation, les codes d'alarme et les états de la machine, les couleurs et leur contraste WCAG, le texte de compilation (le format, les refus et les codes)) et 35 sur le conteneur (14 d'entre eux enregistrent le comportement actuel du format : ordre des entrées, JSON exact, indicateurs ZIP et verdict sur 19 paquets endommagés ; les autres couvrent aller-retour en mémoire et par fichier, mêmes octets pour le même contenu, l'enregistrement d'intégrité, une entrée modifiée, une taille modifiée, une entrée non listée, une entrée manquante, des métadonnées éditées, un fichier qui n'est pas un paquet, des noms d'entrée dangereux et hostiles, une entrée remplacée et un projet invalide, et une comparaison de la description du format avec le code). La CI exécute aussi `cargo fmt --check` et `cargo clippy` avec les avertissements en erreurs, `python -I tools/ci_validate.py` (manifeste, versions, journal des modifications et les huit README) et `tools/sync_firmware_base.py check` (les copies de la base de firmware). Les tests sur ordinateur de la base de firmware (`firmware_base/tests/`) s'exécutent dans EH3D-NODE-BUNGARD, pas ici. Les trente et un crates partagés en ajoutent 1533 : les archives de travail (8), les fichiers des machines Bungard, avec les arcs, cercles et mises à l'échelle HP-GL et les contours Gerber et DXF, ainsi que le mode relatif et les avis sur un format supposé ou une commande non suivie (99), les contrôleurs de machine sur une ligne simulée (198) et la scène, les vues, les thèmes et les mots de l'interface en huit langues (88), les fenêtres Ouvrir et Enregistrer (7), les machines et stations du serveur (8) et la carte des hauteurs de la table (17) le client du nœud de la tête de perçage, avec l'anneau de LED et la photo (10), le lecteur d'images PGM et PNG (7), la simulation à sec et le résumé avant un travail (23) et l'analyseur de qualité (43) : les trous, les canaux fraisés, la qualité de la photo, le profil et le verdict, et les éléments partagés des formats de conteneur : l'enregistrement d'intégrité, le hachage du contenu, la règle des noms et le JSON canonique, ainsi que le lecteur et l'écrivain génériques avec la politique stricte, les codes `EH3D-PKG` et le remplacement atomique (89), le conteneur de projet `.eh3d` à branches : enregistrements, références, permissions, scellé, signatures, fichiers endommagés, pièces jointes et ligne de commande (160), et le client du serveur : connexion et renouvellement, les refus par code avec leur texte en huit langues, les nouvelles tentatives à pauses croissantes, l'état du lien et un jeton qui n'est jamais affiché (173) et le cadre à panneaux : la disposition et ses réparations, la géométrie du glissement, la forme texte et les espaces de travail, les raccourcis et les menus, les propositions de chaque secteur et le dessin avec egui (136). Le diagnostic commun (6), la base de matériaux, de circuits et d'usinage (104) et celle des matériaux d'impression 3D (38) sont comptés dans le même total. Le catalogue des imprimantes 3D en compte 26 de plus. La visionneuse de pièces jointes en a 64. La classification unique des fichiers en a 18 et le panneau des pièces jointes 18. La lecture sûre des fichiers en a 49 et l'aide des échantillons privés 14. Les trois kits (les langues, la fenêtre et la ligne de commande) en ont 50 : 6, 25 et 19. Les trois catalogues en ont 61 : 21, 19 et 21. Le canevas de la carte graphique en a 6, dessinés sans fenêtre et relus. Les fonctionnalités optionnelles en ajoutent 65, toutes exécutées dans la CI : la résolution mDNS du client (194 tests du client au total) et le dessin avec egui du cadre à panneaux (170 au total), de la visionneuse (66) et du panneau des pièces jointes (22) et du panneau du serveur (92 tests du crate des vues au total) ; 4 tests de la visionneuse utilisent la vraie bibliothèque PDF. Les chiffres sont ceux mesurés sous Windows ; 4 tests de plus sont marqués comme ignorés et Linux en exécute un de plus dans les modules.

## 🏗️ Compilation et publication

La version se trouve dans `Cargo.toml` et dans `eh3d.project.json`, et chaque version a son entrée dans [CHANGELOG.md](CHANGELOG.md). Les versions sont publiées sur GitHub ; la bibliothèque s'utilise comme crate Rust depuis ce dépôt et n'est pas sur crates.io.

## 📂 Structure du dépôt

<p align="center">
  <img src="images/repository-structure.svg" alt="Structure du dépôt EH3D-COMMON" width="100%">
</p>

<details>
<summary>Version texte de l'arborescence</summary>

```text
EH3D-COMMON/
├── src/
│   ├── container.rs                             le paquet : lecture, écriture, intégrité et limites
│   ├── project.rs                               les métadonnées et leur validation
│   ├── telemetry.rs                             axes, broche, états et codes d'alarme
│   ├── build.rs                                 quelle compilation tourne : dépôt, version, commit et type, en petit JSON
│   └── theme.rs error.rs lib.rs                 les couleurs avec contraste, les erreurs et la racine du crate
├── crates/                                      crates partagés : vue, ZIP, fichiers machine, contrôleurs, tête, qualité, images, résumé
├── firmware_base/
│   ├── core/                                    sans matériel : réglages, auth, plan réseau
│   ├── main/                                    code ESP-IDF : réseau, stockage, API du panneau
│   ├── tests/                                   les tests sur ordinateur de tout cela
│   ├── tools/                                   empaquette le panneau ; liste les lignes sdkconfig ignorées
│   └── manifest.json                            quel fichier va dans quel nœud
├── tests/                                       le paquet : allers-retours, entrées modifiées, manquantes et non listées, noms dangereux
├── examples/                                    comment utiliser le texte de compilation partagé
├── docs/                                        le format, la base de firmware et les données des deux images
├── tools/                                       contrôle de la CI et du README, synchronisation de la base de firmware et outils d'images
├── images/                                      bannière et images d'Architecture et de Structure du dépôt
├── .github/                                     workflows de CI et de publication, modèles d'issues et de pull requests
├── eh3d.project.json                            manifeste : version, rôle, maturité et commande de compilation
├── Cargo.toml Cargo.lock                        le paquet Rust et ses dépendances figées
├── rust-toolchain.toml                          la toolchain Rust épinglée
├── test.sh test.bat                             les vérifications de la CI Rust, à la main
├── CHANGELOG.md                                 ce qui a changé dans chaque version
├── SECURITY.md SUPPORT.md                       signaler une vulnérabilité et poser des questions
└── CONTRIBUTING.md CODE_OF_CONDUCT.md LICENSE   contribuer, code de conduite et licence
```

</details>

## 🗺️ Feuille de route et limites connues

**Limites connues aujourd'hui**

* Les formats de projet n'ont été exercés que sur un ordinateur, jamais avec une machine réelle.
* Le paquet `.eh3dproj` n'est ni signé ni chiffré, et la bibliothèque n'a pas eu de revue indépendante.
* Il n'y a pas de migration, car 1.0.0 est le premier format.
* La base de firmware n'a jamais tourné sur une carte.
* La bibliothèque n'est pas publiée sur crates.io.

**Ensuite**

* Faire ouvrir et enregistrer un projet avec elle par le premier programme de la suite (EH3D-CORE-LIBS d'abord).
* Vérifier que les copies de la base de firmware dans tous les nœuds restent identiques.
* Décider si les paquets ont besoin d'une signature facultative.

## 🌍 Langues

Le README et les textes existent en anglais, espagnol, français, italien, allemand, chinois, japonais et portugais européen.

## 🔗 Projets liés

* [EH3D-CORE-LIBS](https://github.com/JuanenRac/EH3D-CORE-LIBS) : les analyseurs (Excellon, Gerber, G-code), les bibliothèques de raster, de géométrie et de FAO et les écrivains Gerber et Excellon
* [EH3D-NODE-BUNGARD](https://github.com/JuanenRac/EH3D-NODE-BUNGARD) : le premier nœud qui garde une copie de la base de firmware
* [EH3D-SERVER](https://github.com/JuanenRac/EH3D-SERVER) : le centre de la famille ; il utilise les crates de résumé, d'inspection et de diagnostic de ce dépôt, pas encore le conteneur de projet
* [EH3D-PHOENIX-PCB](https://github.com/JuanenRac/EH3D-PHOENIX-PCB) : l'outil de conception de la famille, avec ses frères [EH3D-VALIDATION-LAB](https://github.com/JuanenRac/EH3D-VALIDATION-LAB) et [EH3D-PHOENIX-CAD](https://github.com/JuanenRac/EH3D-PHOENIX-CAD) ; il construit son propre format de projet sur `eh3d-container` et signale chaque échec avec `eh3d-diagnostic`
* [EH3D-DOCS](https://github.com/JuanenRac/EH3D-DOCS) : le centre de documentation de la suite et sa carte des projets
* [HYDRA-UMC](https://github.com/JuanenRac/HYDRA-UMC) : la plateforme de robotique dont la suite doit piloter les machines à l'avenir

## 📚 Documentation

* [Format de projet](docs/FORMAT.md) : les entrées, les métadonnées, l'enregistrement d'intégrité et les règles pour les lecteurs.
* [La base de firmware](docs/FIRMWARE_BASE.md) : ce qui est partagé, comment cela reste identique et comment ajouter un nœud.
* [Journal des modifications](CHANGELOG.md)
* [Utiliser les crates](docs/CONSUMING.md) : les dossiers voisins, la ligne de chemin et de version, les fonctionnalités et les étiquettes avec lesquelles la CI compile.
* [Erreurs des lecteurs de fichiers](docs/FORMAT_ERRORS.md) : les codes stables, avec la ligne et la colonne, des lecteurs du fichier de perçage, du tracé et du dessin.
* [Le client du serveur](docs/SERVER_CLIENT.md) : connexion et renouvellement, les erreurs par code en huit langues, les nouvelles tentatives, l'état du lien, les clés et la migration de chaque programme.
* [Signer le paquet d'un serveur](docs/SIGN_REQUEST.md) : `eh3d-project sign-request` signe sur l'ordinateur du propriétaire ce qu'EH3D-SERVER demande de signer ; les étapes pour un programme à fenêtres.
* [Le texte de compilation](docs/BUILD.md) : le petit JSON qu'un programme porte pour dire quelle compilation il est, comment l'intégrer et ses codes.
* [Les contrôleurs de machine](docs/CONTROLLERS.md) : ce qui est piloté (GRBL, Marlin, Klipper par HTTP), les machines simulées et le câble défaillant pour les essayer sans rien de branché, les numéros des erreurs et la façon dont chacun arrête une machine qui se tait.

## 🤝 Contribuer et communauté

* Avant une pull request, exécute `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test`, `python -I tools/ci_validate.py` et `python -I tools/sync_firmware_base.py check` : tout doit réussir. Voir [CONTRIBUTING.md](CONTRIBUTING.md) et le [code de conduite](CODE_OF_CONDUCT.md).
* Le README existe en huit langues : une modification du texte se fait dans les huit fichiers, et les deux images sont dessinées à partir de `docs/architecture.json` et `docs/structure.json` par `tools/make_architecture.py` et `tools/make_structure.py`.
* Une modification de la base de firmware se fait dans un nœud, s'importe avec `tools/sync_firmware_base.py import` et se synchronise dans les autres ; ne modifie jamais une copie à la main.
* Signalez une vulnérabilité en privé : [SECURITY.md](SECURITY.md). Questions, idées et rapports : electrohobby3d@gmail.com ([SUPPORT.md](SUPPORT.md)).

## 👤 AUTEUR

**JuanenRac (Electro Hobby 3D)** · electrohobby3d@gmail.com

## 📜 LICENCE

Logiciel : GPL-3.0-or-later. Voir [LICENSE](LICENSE). Les conceptions matérielles de la suite utilisent la CERN OHL-S.
