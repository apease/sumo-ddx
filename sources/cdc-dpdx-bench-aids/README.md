# CDC DPDx bench aids

> **Research use only.** These are laboratory bench aids for identifying
> parasites, kept as a free source of diagnostic information for sumo-ddx.
> They are not clinical guidance.

Source: the "Bench Aids" list on CDC DPDx, Diagnostic Procedures,
https://www.cdc.gov/dpdx/diagnosticprocedures/index.html. DPDx is the
laboratory identification service for parasites of public health concern of
the US Centers for Disease Control and Prevention, Division of Parasitic
Diseases and Malaria. All 29 files were retrieved on 2026-12-28 from
`https://www.cdc.gov/dpdx/resources/pdf/benchAids/` (and `.../benchaids/malaria/`
for the screwworm aids), unchanged.

## Licences

None of the files carries a copyright or licence statement in its text. The
licence below follows from who wrote each one.

| Files | Author | Licence | Use in sumo-ddx |
|---|---|---|---|
| 22 CDC bench aids (all files not listed below) | CDC | US government work, public domain in the US (17 U.S.C. 105). CDC asks that it be credited | allowed |
| `Introduction_filariasis_who.pdf`, `Wbancrofti_Lloa_benchaid_who.pdf`, `Brugia_benchaid_who.pdf`, `Mansonella_benchaid_who.pdf`, `Artifacts_benchaid_who.pdf`, `Oncho_Mansonella_benchaid_who.pdf` | World Health Organization (Bench aids for the diagnosis of filarial infections, scanned in 2005) | WHO copyright; no open licence stated | **not cleared**: kept local only (gitignored) until the licence is confirmed |
| `Congo_Bench_Aid_vF.pdf` | Ministry of Health, Democratic Republic of the Congo, Programme National de Lutte Contre le Paludisme (in French) | not stated | **not cleared**: kept local only (gitignored) until the licence is confirmed |

Credit line for the CDC files: "Source: CDC DPDx, Laboratory Identification
of Parasites of Public Health Concern, https://www.cdc.gov/dpdx/."

## Files

| File | Bench aid |
|---|---|
| `Malaria_procedures_benchaid.pdf` | Preparation of blood smears |
| `malaria_staining_benchaid.pdf` | Staining for malaria parasites |
| `Pfalciparum_benchaidV2.pdf` | Laboratory diagnosis of Plasmodium falciparum |
| `Pvivax_benchaidV2.pdf` | Laboratory diagnosis of Plasmodium vivax |
| `Povale_benchaidV2.pdf` | Laboratory diagnosis of Plasmodium ovale |
| `Pmalariae_benchaidV2.pdf` | Laboratory diagnosis of Plasmodium malariae |
| `Parasitemia_and_LifeCycle.pdf` | Calculating percent parasitemia, and the life cycle of Plasmodium species |
| `Malaria_Comparison_p1-2.pdf` | Comparison of the Plasmodium species that cause human malaria |
| `Malaria_Comparison_p3-6.pdf` | Plasmodium spp. blood stage parasites, thin blood smears |
| `Malaria_Comparison_p7-8.pdf` | Plasmodium spp. blood stage parasites, thick blood smears |
| `Congo_Bench_Aid_vF.pdf` | Planches pour le diagnostic microscopique du paludisme (French) |
| `Babesia_benchaid.pdf` | Laboratory diagnosis of Babesia spp. |
| `Introduction_filariasis_who.pdf` | Introduction and characteristics of common human filarial parasites |
| `Wbancrofti_Lloa_benchaid_who.pdf` | Plate 1: Wuchereria bancrofti, Loa loa |
| `Brugia_benchaid_who.pdf` | Plate 2: Brugia malayi, Brugia timori |
| `Mansonella_benchaid_who.pdf` | Plate 3: Mansonella perstans, Mansonella ozzardi |
| `Artifacts_benchaid_who.pdf` | Plate 4: techniques, artifacts, oddities |
| `Oncho_Mansonella_benchaid_who.pdf` | Plate 5: Onchocerca volvulus, Mansonella streptocerca |
| `Coccidia_benchaid.pdf` | Key points for laboratory identification of Cyclospora, Cryptosporidium and Cystoisospora |
| `Cyclospora_benchaid.pdf` | Key points for laboratory diagnosis of cyclosporiasis |
| `cystoisospora_benchaid.pdf` | Key points for laboratory diagnosis of cystoisosporiasis |
| `Entamoeba_benchaid.pdf` | Laboratory diagnosis of amebiasis |
| `Blasto_benchaid.pdf` | Laboratory diagnosis of Blastocystis hominis infection |
| `Crypto_benchaid.pdf` | Laboratory diagnosis of cryptosporidiosis |
| `Giardia_benchaid.pdf` | Laboratory diagnosis of giardiasis |
| `NWS-lab-bench-aid-508.pdf` | Laboratory identification of New World screwworm |
| `NWS-Bench-Aid-508-es.pdf` | Identificacion en laboratorio del gusano barrenador del Nuevo Mundo (Spanish) |
| `NWS-telediagnosis-bench-aid-508.pdf` | Telediagnosis of New World screwworm |
| `NWS-teledx-bench-aid-Spanish-508.pdf` | Telediagnostico del gusano barrenador del Nuevo Mundo (Spanish) |

The six WHO plates are scanned images with no text layer.

## Uses

- Laboratory findings that distinguish the parasitic diseases (for example
  the four Plasmodium species, the filariae, the intestinal protozoa), for
  the lab layer of the plan (item 4), linking a `DiagnosticProcess` to the
  findings it reveals.
- Test findings for sumo-ddx's chapter B conditions.
