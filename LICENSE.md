# Licences

## nl2kif-rs

The code and documentation of nl2kif-rs are licensed under the GNU General
Public License, version 3 (GPL-3.0). The full text is in `LICENSE`.

That licence does **not** cover the third-party text described below. Each
piece of that text keeps the licence of its source.

## Case sentences in doc/report-clinical-cases-sentences.tsv

`doc/report-clinical-cases-sentences.tsv` is the data behind
`doc/report-clinical-cases.md`. It has one row for each of 6,670 unique
English sentences, taken from 783 case presentations. The columns are:

| Column | Contents |
|---|---|
| `translated` | whether nl2kif produced a translation |
| `finding_terms` | SUMO terms whose English names occur in the sentence |
| `issues` | the report's issue tags, I1 to I13 |
| `reason` | nl2kif's reason when there is no translation |
| `cases` | every case the sentence occurs in: `pmc:PMCID`, `synthetic:ddxplus-test-N` or `synthetic:NAME` |
| `licenses` | the SPDX licence of each source of the sentence |
| `sentence` | the sentence |

The `sentence` column is third-party text. The other columns are generated
by nl2kif-rs and are GPL-3.0.

### Sources and licences

| Source | Cases | Licence |
|---|---:|---|
| PubMed Central open-access case reports | 498 articles | per article, listed below |
| DDXPlus test-split patients | 279 | CC BY 4.0 |
| Synthetic case presentations written by the nl2kif-rs author | 6 | CC BY 4.0 |

PubMed Central (PMC) is the free full-text archive of biomedical literature
of the US National Library of Medicine: https://pmc.ncbi.nlm.nih.gov/.
Only articles in its open-access subset were used. Each article is under the
licence its publisher gives it; PMC itself grants none. Every article is at
`https://pmc.ncbi.nlm.nih.gov/articles/PMCID/`.

The 498 articles have these licences:

| Licence | Articles | Commercial use | Adaptations shared under the same licence |
|---|---:|---|---|
| CC BY 4.0 (https://creativecommons.org/licenses/by/4.0/) | 223 | yes | no |
| CC BY 3.0 (https://creativecommons.org/licenses/by/3.0/) | 112 | yes | no |
| CC BY 2.5 (https://creativecommons.org/licenses/by/2.5/) | 2 | yes | no |
| CC BY 2.0 (https://creativecommons.org/licenses/by/2.0/) | 7 | yes | no |
| CC BY-NC 4.0 (https://creativecommons.org/licenses/by-nc/4.0/) | 91 | no | no |
| CC BY-NC 3.0 (https://creativecommons.org/licenses/by-nc/3.0/) | 16 | no | no |
| CC BY-NC-SA 4.0 (https://creativecommons.org/licenses/by-nc-sa/4.0/) | 26 | no | yes |
| CC BY-NC-SA 3.0 (https://creativecommons.org/licenses/by-nc-sa/3.0/) | 21 | no | yes |

No article under a NoDerivatives (ND) licence, or under any other or unclear
licence, was used.

DDXPlus: Fansi Tchango A, Goel R, Wen Z, Martel J, Ghosn J. DDXPlus: A New
Dataset For Automatic Medical Diagnosis. NeurIPS Datasets and Benchmarks,
2022. https://figshare.com/articles/dataset/DDXPlus_Dataset/20043374.
Licensed under CC BY 4.0. Each patient's evidence is written out as the
English text of the questionnaire items it answers.

### Changes made to the source text

- From each PMC article, only the case section before the first sentence
  that names the final condition was used. Citations and figures were
  removed.
- The text was split into sentences, runs of white space were reduced to
  one space, and repeated sentences were kept once.
- No sentence was otherwise changed.

### Using the sentences

- A sentence may be reused under the licence of each of its sources, given
  in the `licenses` column, with attribution to the article named in the
  `cases` column.
- A row with an NC licence may not be used commercially. A row with an SA
  licence must be shared, if adapted, under the same licence.
- A sentence that occurs in several sources may be used under the licence
  of any one of them.

### PMC articles quoted

Authors are given as the first author, followed by "et al." when there are
more than two. Titles and names are given in ASCII; accents are dropped.

| PMC id | Authors | Title | Journal | Year | Licence |
|---|---|---|---|---|---|
| PMC2729276 | Trimeche Ajmi S et al. | Benzylthiouracil-induced glomerulonephritis. | Case reports in medicine | 2009 | CC-BY-3.0 |
| PMC2799961 | Cha JM et al. | Eosinophilic gastroenteritis with eosinophilic dermatitis. | Yonsei medical journal | 2010 | CC-BY-NC-3.0 |
| PMC2801527 | Makaryus JN et al. | Fever associated with gastrointestinal shigellosis unmasks probable brugada syndrome. | Case reports in medicine | 2009 | CC-BY-3.0 |
| PMC2929636 | Persad P et al. | Adult Onset Still's Disease and Rocky Mountain Spotted Fever. | Case reports in medicine | 2010 | CC-BY-3.0 |
| PMC3019027 | Lancrajan C et al. | Erythrodermic atopic dermatitis with late onset--case presentation. | Journal of medicine and life | 2010 | CC-BY-2.0 |
| PMC3040088 | Geetha JP et al. | JAK2 Negative Polycythemia Vera. | Journal of laboratory physicians | 2010 | CC-BY-2.0 |
| PMC3130996 | Ooi C and Zawar V | Hyperaesthesia following genital herpes: a case report. | Dermatology research and practice | 2011 | CC-BY-3.0 |
| PMC3168091 | Aravind VK and Krishnaram VD | Pediatric bipolar disorder. | Indian journal of psychological medicine | 2009 | CC-BY-NC-SA-3.0 |
| PMC3180831 | Tamgadge S et al. | Pemphigus vulgaris. | Contemporary clinical dentistry | 2011 | CC-BY-NC-SA-3.0 |
| PMC3341746 | Sudarshan R et al. | Uremic stomatitis. | Contemporary clinical dentistry | 2012 | CC-BY-NC-SA-3.0 |
| PMC3420374 | Ouertatani L et al. | Nasopharyngeal actinomycosis. | Case reports in otolaryngology | 2011 | CC-BY-3.0 |
| PMC3522539 | Layden BT et al. | Primary hyperaldosteronism: challenges in subtype classification. | BMC research notes | 2012 | CC-BY-2.0 |
| PMC3639802 | Dongo AE et al. | Lassa fever presenting as acute abdomen: a case series. | Virology journal | 2013 | CC-BY-2.0 |
| PMC3762016 | Gopakumar H and Ramachandran S | Congenital chikungunya. | Journal of clinical neonatology | 2012 | CC-BY-NC-SA-3.0 |
| PMC4206056 | Gulleroglu K et al. | Neuroblastoma accompanied by hyperaldosteronism. | Journal of renal injury prevention | 2014 | CC-BY-4.0 |
| PMC4211224 | Padmavathi B et al. | Oral Crohn's disease. | Journal of oral and maxillofacial pathology : JOMFP | 2014 | CC-BY-NC-SA-3.0 |
| PMC4251232 | Harter KR et al. | Chikungunya fever in Los Angeles, California. | The western journal of emergency medicine | 2014 | CC-BY-NC-4.0 |
| PMC4255215 | Ayatollahi J et al. | Severe abdominal pain as the first manifestation of rabies. | Jundishapur journal of microbiology | 2014 | CC-BY-NC-4.0 |
| PMC4290190 | Mohanarao TS et al. | Childhood lichen planus pemphigoides triggered by chickenpox. | Indian dermatology online journal | 2014 | CC-BY-NC-SA-3.0 |
| PMC4320529 | Romano C et al. | Aminaphtone therapy in patients with type 1 diabetes and albuminuria: a case report. | Journal of medical case reports | 2014 | CC-BY-4.0 |
| PMC4323985 | Baldawa S et al. | Cerebral nocardiosis. | Asian journal of neurosurgery | 2014 | CC-BY-NC-SA-3.0 |
| PMC4341321 | Firoz K et al. | Mania induced by opipramol. | Indian journal of psychological medicine | 2015 | CC-BY-NC-SA-3.0 |
| PMC4359520 | Chroni E et al. | Pure sensory chronic inflammatory polyneuropathy: rapid deterioration after steroid treatment. | BMC neurology | 2015 | CC-BY-4.0 |
| PMC4386108 | Caetano A et al. | Amyloid spells and high blood pressure: imminent danger? | Case reports in neurology | 2015 | CC-BY-NC-3.0 |
| PMC4414654 | Jo YM et al. | Cluster of serogroup W-135 meningococcal disease in 3 military recruits. | Journal of Korean medical science | 2015 | CC-BY-NC-4.0 |
| PMC4448534 | Kyei NN et al. | Imported Lassa fever: a report of 2 cases in Ghana. | BMC infectious diseases | 2015 | CC-BY-4.0 |
| PMC4540546 | Matteoda MA et al. | Cutaneous polyarteritis nodosa. | Anais brasileiros de dermatologia | 2015 | CC-BY-NC-4.0 |
| PMC4545991 | Mori F et al. | A kwashiorkor case due to the use of an exclusive rice milk diet to treat atopic dermatitis. | Nutrition journal | 2015 | CC-BY-4.0 |
| PMC4553842 | Sri KN et al. | Genital donovanosis with malignant transformation: An interesting case report. | Indian journal of sexually transmitted diseases and AIDS | 2014 | CC-BY-NC-SA-3.0 |
| PMC4553844 | Agrawal PG et al. | Congenital syphilis: The continuing scourge. | Indian journal of sexually transmitted diseases and AIDS | 2014 | CC-BY-NC-SA-3.0 |
| PMC4584670 | Torre JA et al. | Pertussis: the resurgence of a public health threat. | Autopsy & case reports | 2015 | CC-BY-NC-3.0 |
| PMC4612478 | Ismail I et al. | Cardiac lipoma. | Journal of community hospital internal medicine perspectives | 2015 | CC-BY-NC-4.0 |
| PMC4650989 | Iwama E et al. | Multifocal BRAF(V600E)-Mutated Melanoma in situ on the Foot. | Case reports in dermatology | 2015 | CC-BY-NC-4.0 |
| PMC4696192 | Tabaran AF et al. | Congenital diaphragmatic hernia with concurrent aplasia of the pericardium in a foal. | BMC veterinary research | 2015 | CC-BY-4.0 |
| PMC4698953 | Magan-Fernandez A et al. | Two cases of an atypical presentation of necrotizing stomatitis. | Journal of periodontal & implant science | 2015 | CC-BY-NC-3.0 |
| PMC4707979 | Tse G et al. | Tuberculous Constrictive Pericarditis. | Research in cardiovascular medicine | 2015 | CC-BY-NC-4.0 |
| PMC4710886 | Salaria N et al. | Inflammatory Septal Nasal Polyp. | Iranian journal of otorhinolaryngology | 2015 | CC-BY-3.0 |
| PMC4738506 | Lunge SB et al. | Malignant Mediterranean spotted fever. | Indian dermatology online journal | 2015 | CC-BY-NC-SA-3.0 |
| PMC4744069 | Abusaada K et al. | Successful Treatment of Human Monocytic Ehrlichiosis with Rifampin. | Cureus | 2016 | CC-BY-3.0 |
| PMC4759734 | Li YF et al. | Plague in China 2014-All sporadic case report of pneumonic plague. | BMC infectious diseases | 2016 | CC-BY-4.0 |
| PMC4763575 | George A and Vidyadharan S | Hansen's disease in association with immune reconstitution inflammatory syndrome. | Indian dermatology online journal | 2016 | CC-BY-NC-SA-3.0 |
| PMC4777935 | Lee MH et al. | Vitamin A Deficiency Presenting with 'Itchy Eyes'. | Case reports in ophthalmology | 2015 | CC-BY-NC-4.0 |
| PMC4778278 | Azarkar Z and Bidaki MZ | A case report of inhalation anthrax acquired naturally. | BMC research notes | 2016 | CC-BY-4.0 |
| PMC4839135 | Talotta R et al. | Reactivation of occult hepatitis B virus infection under treatment with abatacept: a case report. | BMC pharmacology & toxicology | 2016 | CC-BY-4.0 |
| PMC4862122 | Jayasinghe NS et al. | Dengue fever with diffuse cerebral hemorrhages, subdural hematoma and cranial diabetes insipidus. | BMC research notes | 2016 | CC-BY-4.0 |
| PMC4869252 | Osthoff M et al. | Louse-borne relapsing fever - report of four cases in Switzerland, June-December 2015. | BMC infectious diseases | 2016 | CC-BY-4.0 |
| PMC4880429 | Amaral FG et al. | Advanced chronic lymphoid leukemia with severe bronchopneumonia: an Autopsy Case Report. | Autopsy & case reports | 2016 | CC-BY-NC-3.0 |
| PMC4946959 | Farooq O et al. | Generalized Tetanus Initially Presenting with Dysmasesis. | Cureus | 2016 | CC-BY-3.0 |
| PMC4969845 | Thong L et al. | Herpetic tracheitis in association with rituximab therapy. | Respirology case reports | 2016 | CC-BY-NC-4.0 |
| PMC4976646 | Sharif MR et al. | Streptococcal Pharyngitis in a Two-Month-Old Infant: A Case Report. | Jundishapur journal of microbiology | 2016 | CC-BY-NC-4.0 |
| PMC4978951 | Rosch RE et al. | Narcolepsy Following Yellow Fever Vaccination: A Case Report. | Frontiers in neurology | 2016 | CC-BY-4.0 |
| PMC4996063 | Changchien CH et al. | Free anterolateral thigh flap harvesting from paralytic limbs in post-polio syndrome. | Case reports in plastic surgery & hand surgery | 2016 | CC-BY-NC-4.0 |
| PMC5037093 | Grosse A | Diagnosis of colonic amebiasis and coexisting signet-ring cell carcinoma in intestinal biopsy. | World journal of gastroenterology | 2016 | CC-BY-NC-4.0 |
| PMC5043396 | Fox-Lewis A et al. | Extensive subclinical sinusitis leading to Moraxella osloensis meningitis. | IDCases | 2016 | CC-BY-4.0 |
| PMC5078903 | Dixit S et al. | Scleroderma and dentistry: Two case reports. | Journal of medical case reports | 2016 | CC-BY-4.0 |
| PMC5088677 | Tanaka K et al. | Hyperkalemia and acute kidney failure associated with preoperative uterine artery embolization for a large uterine fibroid: a case report. | Journal of medical case reports | 2016 | CC-BY-4.0 |
| PMC5097441 | Nishio T et al. | Development of rhabdomyolysis in a child after norovirus gastroenteritis. | BMC pediatrics | 2016 | CC-BY-4.0 |
| PMC5122026 | Kallinich T et al. | Juvenile arthritis caused by a novel FAMIN (LACC1) mutation in two children with systemic and extended oligoarticular course. | Pediatric rheumatology online journal | 2016 | CC-BY-4.0 |
| PMC5176076 | Barroso MM et al. | Severe protein-calorie malnutrition in two brothers due to abuse by starvation. | Revista paulista de pediatria : orgao oficial da Sociedade de Pediatria de Sao Paulo | 2016 | CC-BY-4.0 |
| PMC5225580 | Diallo MA et al. | Plasmodium falciparum malaria co-infection with tick-borne relapsing fever in Dakar. | Malaria journal | 2017 | CC-BY-4.0 |
| PMC5292808 | Florens N et al. | Chronic Lyme borreliosis associated with minimal change glomerular disease: a case report. | BMC nephrology | 2017 | CC-BY-4.0 |
| PMC5299812 | Mittal R et al. | Occupational bronchiolitis induced by cotton dust exposure in a nonsmoker. | Indian journal of occupational and environmental medicine | 2016 | CC-BY-NC-SA-3.0 |
| PMC5308532 | Carter-Wicker K et al. | Can trichomoniasis cause pharyngitis? A case report. | SAGE open medical case reports | 2016 | CC-BY-NC-3.0 |
| PMC5366369 | Rafie S et al. | Botulism Outbreak in a Family after Ingestion of Locally Produced Cheese. | Iranian journal of medical sciences | 2017 | CC-BY-NC-SA-3.0 |
| PMC5369256 | Mathew MJ et al. | Midline depressed skull fracture presenting with quadriplegia: A rare phenomenon. | Surgical neurology international | 2017 | CC-BY-NC-SA-3.0 |
| PMC5380206 | Okui M et al. | Pure Red Cell Aplasia Associated with Good Syndrome. | The Korean journal of thoracic and cardiovascular surgery | 2017 | CC-BY-NC-4.0 |
| PMC5385775 | Celenk C and Celenk P | Calcification of the submandibular gland in a patient with chickenpox. | The Indian journal of radiology & imaging | 2017 | CC-BY-NC-SA-3.0 |
| PMC5387320 | Ishida M et al. | A case report of brief psychotic disorder with catalepsy associated with sequential life-threatening events in a patient with advanced cancer. | BioPsychoSocial medicine | 2017 | CC-BY-4.0 |
| PMC5392982 | Hora AS et al. | Report of the first clinical case of intestinal trichomoniasis caused by Tritrichomonas foetus in a cat with chronic diarrhoea in Brazil. | BMC veterinary research | 2017 | CC-BY-4.0 |
| PMC5394404 | Spernovasilis N et al. | Severe Murine Typhus Presenting with Acalculous Cholecystitis: A Case Report and Literature Review. | Case reports in medicine | 2017 | CC-BY-4.0 |
| PMC5395984 | Verma R et al. | Ominous lung cavity "Tambourine sign". | World journal of clinical cases | 2017 | CC-BY-NC-4.0 |
| PMC5409377 | Fahmi A et al. | Bilateral platysma dystonia. | Asian journal of neurosurgery | 2017 | CC-BY-NC-SA-3.0 |
| PMC5433131 | Vasavada D et al. | Retinal Vascular Occlusion Secondary to Retrobulbar Injection: Case Report and Literature Review. | Middle East African journal of ophthalmology | 2017 | CC-BY-NC-SA-3.0 |
| PMC5470564 | da Fonseca LG et al. | Malignant paratesticular mesothelioma. | Autopsy & case reports | 2014 | CC-BY-NC-3.0 |
| PMC5525220 | Bai Y et al. | Tertiary syphilis in the lumbar spine: a case report. | BMC infectious diseases | 2017 | CC-BY-4.0 |
| PMC5530416 | Koufakis T et al. | Pertussis Reinfection in an Adult: A Cause of Persistent Cough Not to Be Ignored. | Case reports in infectious diseases | 2017 | CC-BY-4.0 |
| PMC5556215 | Lu H et al. | Tophaceous gout causing lumbar stenosis: A case report. | Medicine | 2017 | CC-BY-NC-4.0 |
| PMC5576302 | Nicastri E et al. | Acute rhabdomyolysis and delayed pericardial effusion in an Italian patient with Ebola virus disease: a case report. | BMC infectious diseases | 2017 | CC-BY-4.0 |
| PMC5604400 | Ohyama N et al. | A childhood-onset intestinal toxemia botulism during chemotherapy for relapsed acute leukemia. | Annals of clinical microbiology and antimicrobials | 2017 | CC-BY-4.0 |
| PMC5651589 | Sountharalingam S et al. | Opsoclonus myoclonus syndrome in a patient with Japanese encephalitis: a case report. | Journal of medical case reports | 2017 | CC-BY-4.0 |
| PMC5658925 | Schulte M et al. | Effective and rapid treatment of wound botulism, a case report. | BMC surgery | 2017 | CC-BY-4.0 |
| PMC5660457 | Dalugama C and Gawarammana IB | Dengue hemorrhagic fever complicated with transient diabetic ketoacidosis: a case report. | Journal of medical case reports | 2017 | CC-BY-4.0 |
| PMC5669527 | Tabet R et al. | Spinal Muscular Atrophy: The Treatment Approved. | Cureus | 2017 | CC-BY-3.0 |
| PMC5671695 | Sakai K et al. | A Case of Nivolumab-Induced Severe Mononeuropathy Multiplex and Rhabdomyolysis. | Case reports in medicine | 2017 | CC-BY-4.0 |
| PMC5721681 | Dalugama C and Gawarammana IB | Dengue hemorrhagic fever complicated with acute liver failure: a case report. | Journal of medical case reports | 2017 | CC-BY-4.0 |
| PMC5733436 | Chepure AH and Ungratwar AK | Olanzapine-induced Psoriasis. | Indian journal of psychological medicine | 2017 | CC-BY-NC-SA-3.0 |
| PMC5744002 | Eom HJ et al. | Ectopic Male Breast Cancer in the Perineum: A Case Report. | Journal of breast cancer | 2017 | CC-BY-NC-4.0 |
| PMC5748105 | Patassi AA et al. | Emergence of Lassa Fever Disease in Northern Togo: Report of Two Cases in Oti District in 2016. | Case reports in infectious diseases | 2017 | CC-BY-4.0 |
| PMC5758955 | Meshram GG et al. | Staphylococcal scalded skin syndrome: A pediatric dermatology case report. | SAGE open medical case reports | 2018 | CC-BY-NC-4.0 |
| PMC5761502 | Datta T and Solomon AJ | Clozapine-induced myocarditis. | Oxford medical case reports | 2018 | CC-BY-NC-4.0 |
| PMC5775773 | Schuster HJ et al. | An adult case with shigellosis-associated encephalopathy. | BMJ case reports | 2018 | CC-BY-NC-4.0 |
| PMC5787928 | Haasnoot PJ and De Vries A | Staphylococcal scalded skin syndrome in a 4-year-old child: a case report. | Journal of medical case reports | 2018 | CC-BY-4.0 |
| PMC5787977 | George T et al. | Hansen's disease: An unusual presentation. | Journal of family medicine and primary care | 2017 | CC-BY-NC-SA-3.0 |
| PMC5788397 | Nattis A et al. | Conjunctival Capillary Hemangioma. | Cureus | 2017 | CC-BY-3.0 |
| PMC5800782 | Subhan M and Sadiq W | Case of Enteric Fever with Bicytopenia. | Cureus | 2017 | CC-BY-3.0 |
| PMC5836209 | Magee J et al. | Sevelamer-Induced Gastrointestinal Injury Presenting as Gastroenteritis. | Case reports in gastroenterology | 2018 | CC-BY-NC-4.0 |
| PMC5848357 | Majumder PD et al. | Scleroderma-related choroiditis. | Oman journal of ophthalmology | 2018 | CC-BY-NC-SA-3.0 |
| PMC5889854 | Leung AKC et al. | A Case of Congenital Syphilis Presenting with Unusual Skin Eruptions. | Case reports in pediatrics | 2018 | CC-BY-4.0 |
| PMC5892326 | Ishida Y et al. | A Rare Form of Corneal Opacity Associated with Spondyloepiphyseal Dysplasia Congenita. | Case reports in ophthalmology | 2018 | CC-BY-NC-4.0 |
| PMC5893202 | Li A et al. | Recurrent pityriasis rosea: A case report. | Human vaccines & immunotherapeutics | 2018 | CC-BY-4.0 |
| PMC5932498 | Sharma P and Yassin M | Invasive Listeriosis of Intracardiac Device. | Case reports in medicine | 2018 | CC-BY-4.0 |
| PMC5968564 | Kaplan K et al. | Substance-induced anxiety disorder after one dose of 3,4-methylenedioxymethamphetamine: a case report. | Journal of medical case reports | 2018 | CC-BY-4.0 |
| PMC5975559 | Andrianaivoarimanana V et al. | Mixed pneumonic plague and nosocomial MDR-bacterial infection of lung: a rare case report. | BMC pulmonary medicine | 2018 | CC-BY-4.0 |
| PMC6034412 | Khanna A et al. | Exophytic benign prostatic hyperplasia presenting with refractory retention: A rare entity. | Indian journal of urology : IJU : journal of the Urological Society of India | 2018 | CC-BY-NC-SA-4.0 |
| PMC6075480 | Essenmacher AC et al. | Stump Appendicitis. | Clinical practice and cases in emergency medicine | 2018 | CC-BY-4.0 |
| PMC6077531 | Larouche V et al. | Extreme and Cyclical Blood Pressure Elevation in a Pheochromocytoma Hypertensive Crisis. | Case reports in endocrinology | 2018 | CC-BY-4.0 |
| PMC6089461 | Maciel GVR et al. | Disseminated mycosis in a patient with yellow fever. | Autopsy & case reports | 2018 | CC-BY-NC-4.0 |
| PMC6122635 | Li XY et al. | First co-infection case of melioidosis and Japanese encephalitis in China. | BMC infectious diseases | 2018 | CC-BY-4.0 |
| PMC6151209 | Matsumoto T et al. | Bilateral Stress Fractures of the Talus Associated with Adult-Acquired Flatfoot Deformities. | Case reports in orthopedics | 2018 | CC-BY-4.0 |
| PMC6186031 | Hicks JK et al. | Identification of a novel MTAP-RAF1 fusion in a soft tissue sarcoma. | Diagnostic pathology | 2018 | CC-BY-4.0 |
| PMC6197512 | Franey DG and Espiridion ED | Anabolic Steroid-induced Mania. | Cureus | 2018 | CC-BY-3.0 |
| PMC6213807 | Muhammad S and Niemela M | Surgical management of coexisting trigeminal neuralgia and hemifacial spasm. | Surgical neurology international | 2018 | CC-BY-NC-SA-4.0 |
| PMC6219340 | Meel R et al. | Giant congenital facial melanocytic nevus. | Oman journal of ophthalmology | 2018 | CC-BY-NC-SA-4.0 |
| PMC6230608 | Bouyarmane W et al. | Unexpected discovery of hemoglobinopathy C/ thalassemia. | Clinical case reports | 2018 | CC-BY-4.0 |
| PMC6233588 | Moreira IL et al. | Paralytic rabies in a goat. | BMC veterinary research | 2018 | CC-BY-4.0 |
| PMC6248865 | Lertdetkajorn K and Sriphrapradang C | Management of Diabetic Ketoacidosis with Dengue Hemorrhagic Fever. | Cureus | 2018 | CC-BY-3.0 |
| PMC6250805 | de Oliveira-Souza R | Phobia of the Supernatural: A Distinct but Poorly Recognized Specific Phobia With an Adverse Impact on Daily Living. | Frontiers in psychiatry | 2018 | CC-BY-4.0 |
| PMC6267010 | O'Brien P and Wong RW | Optic neuritis following diphtheria, tetanus, pertussis, and inactivated poliovirus combined vaccination: a case report. | Journal of medical case reports | 2018 | CC-BY-4.0 |
| PMC6301448 | Runnstrom M et al. | Influenza-induced rhabdomyolysis. | BMJ case reports | 2018 | CC-BY-NC-4.0 |
| PMC6301767 | Mansanguan C and Phumratanaprapin W | Concomitant Plasmodium vivax malaria and murine typhus infection with pulmonary involvement. | BMJ case reports | 2018 | CC-BY-NC-4.0 |
| PMC6311067 | Herath HMLY et al. | Spotted fever rickettsioses causing myocarditis and ARDS: a case from Sri Lanka. | BMC infectious diseases | 2018 | CC-BY-4.0 |
| PMC6324113 | Sethi A and Ramasubramanian S | Double rosette cataract: A striking image! | Indian journal of ophthalmology | 2019 | CC-BY-NC-SA-4.0 |
| PMC6334338 | Rai S et al. | Severe Eosinophilia in Myelodysplastic Syndrome With a Defined and Rare Cytogenetic Abnormality. | Frontiers in immunology | 2018 | CC-BY-4.0 |
| PMC6377989 | Varea-Malo R et al. | Multiple Urethral Hemangiomas Associated with Urethral Stricture: An Uncommon Aetiology for Urethral Bleeding. | Case reports in urology | 2019 | CC-BY-4.0 |
| PMC6381853 | Alwazzeh MJ and Alhashimalsayed ZH | Visceral Leishmaniasis and Glomerulonephritis: A Case Report. | Saudi journal of medicine & medical sciences | 2019 | CC-BY-NC-SA-4.0 |
| PMC6396791 | Abbas H et al. | Malignant Peritoneal Mesothelioma Without Asbestos Exposure. | Gastroenterology research | 2019 | CC-BY-NC-4.0 |
| PMC6415623 | Herrera GC et al. | Amebiasis, a rare cause of acute appendicitis. | Journal of surgical case reports | 2019 | CC-BY-NC-4.0 |
| PMC6416481 | Cnar E et al. | Periorbital Emphysema After Endoscopic Nasal Polyp Surgery. | Turkish journal of ophthalmology | 2019 | CC-BY-2.5 |
| PMC6489396 | Mohan B et al. | Unusual case of intraoperative acute cor pulmonale during spine surgery. | Annals of cardiac anaesthesia | 2019 | CC-BY-NC-SA-4.0 |
| PMC6495557 | Michels S et al. | 18F-FDG PET/CT: an unexpected case of Huntington's disease. | BMC neurology | 2019 | CC-BY-4.0 |
| PMC6505229 | Kafle P et al. | Twenty-Eight-Day-Long Delirium Tremens. | Journal of investigative medicine high impact case reports | 2019 | CC-BY-4.0 |
| PMC6515067 | Lianos GD et al. | Acute Acalculous Cholecystitis with Empyema due to Salmonellosis. | Case reports in gastrointestinal medicine | 2019 | CC-BY-4.0 |
| PMC6524550 | Lee JH et al. | Xanthogranulomatous Pyelonephritis: "Bear's Paw Sign". | Journal of the Belgian Society of Radiology | 2019 | CC-BY-4.0 |
| PMC6555494 | Stenehjem KK et al. | Atypical Presentation of Viral Gastroenteritis in a Three-year-old Child Due to a UNC80 Mutation. | Cureus | 2019 | CC-BY-3.0 |
| PMC6567743 | Liu F et al. | Bradycardia secondary to primary hyperparathyroidism. | The Journal of international medical research | 2019 | CC-BY-NC-4.0 |
| PMC6580825 | Rudingwa P et al. | Intraoperative acute hematuria: Sole clue to mismatch transfusion. | Asian journal of transfusion science | 2019 | CC-BY-NC-SA-4.0 |
| PMC6586112 | Kesbeh Y and Pakbaz Z | Pernicious anemia: a myelodysplastic syndrome look-alike. | Journal of community hospital internal medicine perspectives | 2019 | CC-BY-NC-4.0 |
| PMC6592464 | Tariq M et al. | Catatonic Schizophrenia: Cases with Possible Genetic Predisposition. | Cureus | 2019 | CC-BY-3.0 |
| PMC6592468 | Brewster N et al. | Large Coronary Arteries Mean No Chance of a Heart Attack, Right? An Acute Myocardial Infarction in the Setting of Holding Anticoagulation for a Routine Colonoscopy. | Cureus | 2019 | CC-BY-3.0 |
| PMC6624460 | Kose HC and Hosal MB | A Rare Complication of Oropharyngeal Tularemia: Dacryocystitis. | Turkish journal of ophthalmology | 2019 | CC-BY-2.5 |
| PMC6632616 | Buchanan GD et al. | Allergic contact dermatitis from resin-modified glass ionomers. | Journal of conservative dentistry : JCD | 2019 | CC-BY-NC-SA-4.0 |
| PMC6634284 | Bhatti JM et al. | An Unusual Case of Extensively Drug Resistant Typhoid Fever. | Cureus | 2019 | CC-BY-3.0 |
| PMC6634949 | Marques MA et al. | Secondary lymphedema of limbs and chikungunya fever. | Jornal vascular brasileiro | 2019 | CC-BY-4.0 |
| PMC6639485 | Fluen TW et al. | Listerial mesenteric lymphadenitis in 3 cats. | Journal of veterinary internal medicine | 2019 | CC-BY-NC-4.0 |
| PMC6639573 | Uesugi N et al. | Melanocytic Nevus of the Colon. | Case reports in gastroenterology | 2019 | CC-BY-NC-4.0 |
| PMC6649886 | Albawaliz A et al. | A Case of Prostate Cancer Presenting with Rash. | Cureus | 2019 | CC-BY-3.0 |
| PMC6663285 | Manzoor N et al. | Congenital Adrenal Hyperplasia Presenting as Pulseless Ventricular Tachycardia in a Neonate. | Cureus | 2019 | CC-BY-3.0 |
| PMC6682235 | Morris O et al. | Polymethylmethacrylate Pulmonary Embolism Following Kyphoplasty. | Clinical practice and cases in emergency medicine | 2019 | CC-BY-4.0 |
| PMC6683593 | Karimi S et al. | A 34-year-old Pregnant Woman with Chickenpox Re-infection. | Advanced journal of emergency medicine | 2019 | CC-BY-NC-4.0 |
| PMC6691433 | Rehani V et al. | Post-mumps acute disseminated encephalomyelitis in an adolescent. | Journal of family medicine and primary care | 2019 | CC-BY-NC-SA-4.0 |
| PMC6727461 | Rajkumar N et al. | Para-articular Osteochondroma of Patella with Coexisting Osteoarthritis. | Journal of orthopaedic case reports | 2019 | CC-BY-NC-3.0 |
| PMC6728996 | Wahl AS et al. | Case report: a giant arachnoid cyst masking Alzheimer's disease. | BMC psychiatry | 2019 | CC-BY-4.0 |
| PMC6735640 | Brandao AAGS et al. | Chronic meningococcemia: a rare presentation of meningococcal disease: case report. | Autopsy & case reports | 2012 | CC-BY-NC-3.0 |
| PMC6738228 | Mora N et al. | R-CHOP-Associated Graves' Hyperthyroidism. | Case reports in oncology | 2019 | CC-BY-NC-4.0 |
| PMC6738232 | Morinaga R et al. | Granulocyte Colony-Stimulating Factor-Producing Bladder Cancer. | Case reports in oncology | 2019 | CC-BY-NC-4.0 |
| PMC6745322 | Tan YW et al. | Rare spontaneous intrahepatic portosystemic shunt in hepatitis B-induced cirrhosis: A case report. | World journal of clinical cases | 2019 | CC-BY-NC-4.0 |
| PMC6771440 | Nichols L and Koelmeyer H | Hypertrophic cardiomyopathy masked by pericarditis. | Autopsy & case reports | 2019 | CC-BY-NC-4.0 |
| PMC6786196 | Kumar K et al. | Reversible blindness in a patient with closantel toxicity. | Indian journal of ophthalmology | 2019 | CC-BY-NC-SA-4.0 |
| PMC6815534 | Castro Oliveira S et al. | Ectopic Cushing's Syndrome Unveiling a Metastatic Parotid Carcinoma. | Case reports in endocrinology | 2019 | CC-BY-4.0 |
| PMC6820669 | Sethuraman VK and Balasubramanian K | An Unusual Clinical Presentation of Scrub Typhus. | Cureus | 2019 | CC-BY-3.0 |
| PMC6822071 | Park J et al. | Intracranial abscess from facial cellulitis. | Archives of craniofacial surgery | 2019 | CC-BY-NC-4.0 |
| PMC6822876 | Alatassi EU et al. | Sepsis-induced Hyperleukocytosis in a Preterm. | Cureus | 2019 | CC-BY-3.0 |
| PMC6831954 | Ying L and Yahng JJ | The rare case of De Garengeot hernia: femoral hernia containing perforated appendicitis. | Journal of surgical case reports | 2019 | CC-BY-NC-4.0 |
| PMC6885804 | Ghrewati M et al. | Unforeseen Hodgkin Lymphoma Hidden behind Hypercalcemia. | Case reports in oncological medicine | 2019 | CC-BY-4.0 |
| PMC6909191 | Garcia DPC et al. | Perforated gastric ulcer post mini gastric bypass treated by laparoscopy: A case report. | Annals of medicine and surgery (2012) | 2020 | CC-BY-4.0 |
| PMC6924013 | Marchetti L et al. | Neck paraganglioma and follicular lymphoma: a case report. | Journal of medical case reports | 2019 | CC-BY-4.0 |
| PMC6936744 | Al-Zayer F et al. | Congenital right diaphragmatic hernia in an adult. | Journal of surgical case reports | 2019 | CC-BY-NC-4.0 |
| PMC6950542 | Trnqvist-Johnsen C et al. | First report of Lyme borreliosis leading to cardiac bradydysrhythmia in two cats. | JFMS open reports | 2020 | CC-BY-NC-4.0 |
| PMC7012562 | Quesada D et al. | Pediatric Herpes Zoster. | Clinical practice and cases in emergency medicine | 2020 | CC-BY-4.0 |
| PMC7034153 | Peyman A et al. | Natural Honey-Induced Acanthamoeba keratitis. | Middle East African journal of ophthalmology | 2019 | CC-BY-NC-SA-4.0 |
| PMC7035900 | Tsega Desta T and Naizgi M | Simultaneous Occurrence of Sydenham Chorea with Erythema Marginatum: A Case of Rheumatic Fever. | Pediatric health, medicine and therapeutics | 2020 | CC-BY-NC-3.0 |
| PMC7040390 | Pulst-Korenberg A and Morris SC | Descending Necrotizing Mediastinitis Resulting from Pharyngitis with Perforation of the Aryepiglottic Fold. | Case reports in emergency medicine | 2020 | CC-BY-4.0 |
| PMC7046423 | Hung G et al. | Mobile health application platform 'Corrie' personalises and empowers the heart attack recovery patient experience in the hospital and at home for an underserved heart attack survivor. | BMJ case reports | 2020 | CC-BY-NC-4.0 |
| PMC7048679 | Tahoun M et al. | Mutations in LAMB2 Are Associated With Albuminuria and Optic Nerve Hypoplasia With Hypopituitarism. | The Journal of clinical endocrinology and metabolism | 2020 | CC-BY-4.0 |
| PMC7069155 | Ashok S et al. | Oral malignant melanoma. | Journal of oral and maxillofacial pathology : JOMFP | 2020 | CC-BY-NC-SA-4.0 |
| PMC7073507 | Martinez RA et al. | Mania as Debut of Cushing's Syndrome. | Case reports in psychiatry | 2020 | CC-BY-4.0 |
| PMC7118888 | Sanchez-Lechuga B et al. | Case report: adult onset diabetes with partial pancreatic agenesis and congenital heart disease due to a de novo GATA6 mutation. | BMC medical genetics | 2020 | CC-BY-4.0 |
| PMC7137677 | Toms B | Driveline Sepsis Presenting As Gout. | Cureus | 2020 | CC-BY-3.0 |
| PMC7163343 | Kenney P et al. | Pulmonary Involvement in Acute Rheumatic Fever: A Case Report and Literature Review. | Cureus | 2020 | CC-BY-3.0 |
| PMC7165380 | Im JH et al. | A case of Henoch-Schonlein purpura associated with scrub typhus. | BMC infectious diseases | 2020 | CC-BY-4.0 |
| PMC7175531 | Qin X et al. | Dumbbell shaped craniorbital cavernous hemangioma. | BMC neurology | 2020 | CC-BY-4.0 |
| PMC7202724 | Jamison LS et al. | Pericardial relapse of multiple myeloma. | BMJ case reports | 2020 | CC-BY-NC-4.0 |
| PMC7231792 | Russo FT et al. | Treatment of Acute Lymphoid Leukemia Refractory to Classic First-Line and Rescue Protocols. | International journal of hematology-oncology and stem cell research | 2020 | CC-BY-3.0 |
| PMC7234083 | Al Hillan A et al. | Postcolonoscopy Appendicitis: A Delayed Complication. | Cureus | 2020 | CC-BY-3.0 |
| PMC7243626 | Khan B et al. | Bilateral Optic Neuritis: A Rare Complication of Mumps. | Cureus | 2020 | CC-BY-3.0 |
| PMC7264153 | Mohammadpour M et al. | Anterior Uveitis with Posterior Synechia and Iris Atrophy Following Implantation of a Phakic Intraocular Lens. | International medical case reports journal | 2020 | CC-BY-NC-3.0 |
| PMC7268164 | de Oliveira Leite TF et al. | Ventral incisional hernia case report: A therapeutic challenge. | SAGE open medical case reports | 2020 | CC-BY-NC-4.0 |
| PMC7272362 | Suh KD et al. | Olfactory Function Test for Early Diagnosis of Vascular Dementia. | Korean journal of family medicine | 2020 | CC-BY-NC-4.0 |
| PMC7277029 | Pradhan C et al. | Angle Closure Glaucoma in Retinitis Pigmentosa. | Case reports in ophthalmological medicine | 2020 | CC-BY-4.0 |
| PMC7294819 | Prince S et al. | Case Report on Paediatric Nephrotic Syndrome. | EJIFCC | 2020 | CC-BY-NC-4.0 |
| PMC7295138 | Rizvi Z et al. | Brucellosis: An Elusive Backyard Agent. | Cureus | 2020 | CC-BY-3.0 |
| PMC7297550 | Ninomiya S et al. | Incarcerated femoral hernia treated with elective totally extraperitoneal repair: a case report. | Journal of surgical case reports | 2020 | CC-BY-NC-4.0 |
| PMC7310367 | Santos Junior ELD et al. | Clinical repercussions of Glanders (Burkholderia mallei infection) in a Brazilian child: a case report. | Revista da Sociedade Brasileira de Medicina Tropical | 2020 | CC-BY-4.0 |
| PMC7315670 | Moftakhar B et al. | Neratinib-Induced Duodenal Ulcer: A Case Report. | Breast cancer : basic and clinical research | 2020 | CC-BY-NC-4.0 |
| PMC7372242 | Forouzan P and Cohen PR | Systemic Lupus Erythematosus Presenting as Alopecia Areata. | Cureus | 2020 | CC-BY-3.0 |
| PMC7396027 | Chung AA and Millner PR | Accessory Renal Artery Stenosis and Secondary Hypertension. | Case reports in nephrology | 2020 | CC-BY-4.0 |
| PMC7398210 | Li F et al. | Modified deep anterior lamellar dissection for corneal opacity during vitrectomy: case reports. | BMC ophthalmology | 2020 | CC-BY-4.0 |
| PMC7399729 | Jensen KV and Abba-Aji A | Isotretinoin-Induced Delusional Disorder, Somatic Subtype. | Case reports in dermatological medicine | 2020 | CC-BY-4.0 |
| PMC7400073 | Damian L et al. | Rheumatoid Arthritis and CLOVES Syndrome: A Tricky Diagnosis. | Diagnostics (Basel, Switzerland) | 2020 | CC-BY-4.0 |
| PMC7427037 | Kunnumpurath A and Kamoga GR | Ehrlichiosis-Induced Atrial Flutter: An Unusual Cause of Atrial Flutter. | Journal of investigative medicine high impact case reports | 2020 | CC-BY-NC-4.0 |
| PMC7457373 | Matsuo M et al. | Metastatic colon cancer of the small intestine diagnosed using genetic analysis: a case report. | Diagnostic pathology | 2020 | CC-BY-4.0 |
| PMC7500735 | Mayfield J et al. | Childhood Pityriasis Rosea With Multiple Herald Patches. | Cureus | 2020 | CC-BY-3.0 |
| PMC7522602 | Campos-Barrera E et al. | Subacute Thyroiditis Associated with COVID-19. | Case reports in endocrinology | 2020 | CC-BY-4.0 |
| PMC7580480 | Khanal D et al. | Congenital Adrenal Hyperplasia with Salt Wasting Crisis: A Case Report. | JNMA; journal of the Nepal Medical Association | 2020 | CC-BY-4.0 |
| PMC7598775 | Zhou H and Guo S | Two cases of imported pneumonic plague in Beijing, China. | Medicine | 2020 | CC-BY-4.0 |
| PMC7607955 | Tanrverdi B et al. | Proximal tibiofibular dislocation accompanied by bucket-handle meniscal tear: Case report. | Joint diseases and related surgery | 2020 | CC-BY-NC-4.0 |
| PMC7655140 | Trovik LH et al. | Hemophagocytic lymphohistiocytosis and miliary tuberculosis in a previously healthy individual: a case report. | Journal of medical case reports | 2020 | CC-BY-4.0 |
| PMC7656866 | Shaikh G et al. | Systemic Bartonellosis Manifesting With Endocarditis and Membranoproliferative Glomerulonephritis. | Journal of investigative medicine high impact case reports | 2020 | CC-BY-NC-4.0 |
| PMC7657026 | Espinosa-Barberi G et al. | Surgical management of complicated inflammatory glaucoma. | GMS ophthalmology cases | 2020 | CC-BY-4.0 |
| PMC7672398 | Silva TS et al. | Primary hypothyroidism with exuberant dermatological manifestations. | Anais brasileiros de dermatologia | 2020 | CC-BY-4.0 |
| PMC7690502 | Gupta S et al. | Zoledronic acid induced unilateral anterior uveitis. | Indian journal of ophthalmology | 2020 | CC-BY-NC-SA-4.0 |
| PMC7692715 | Gecaite A et al. | Erysipelas Complicated with Acute Exudative Pericarditis. | Medicina (Kaunas, Lithuania) | 2020 | CC-BY-4.0 |
| PMC7704017 | Gopal N et al. | A Rare Congenital Cause of Epilepsy. | Cureus | 2020 | CC-BY-3.0 |
| PMC7705770 | Sawalha K et al. | COVID-19-Induced Acute Bilateral Optic Neuritis. | Journal of investigative medicine high impact case reports | 2020 | CC-BY-NC-4.0 |
| PMC7720066 | Bielach-Bazyluk A et al. | Cutaneous Rosai - Dorfman disease in a patient with late syphilis and cervical cancer - case report and a review of literature. | BMC dermatology | 2020 | CC-BY-4.0 |
| PMC7722270 | Ono K et al. | Reactive arthritis after COVID-19 infection. | RMD open | 2020 | CC-BY-NC-4.0 |
| PMC7728737 | Jacob A et al. | Case Report: CMV-Associated Congenital Nephrotic Syndrome. | Frontiers in pediatrics | 2020 | CC-BY-4.0 |
| PMC7737330 | Tajti J et al. | Incarcerated gallbladder in inguinal hernia: a case report and literature review. | BMC gastroenterology | 2020 | CC-BY-4.0 |
| PMC7739549 | Stan C et al. | Migraine or Acute Angle Closure? | Romanian journal of ophthalmology | 2020 | CC-BY-2.0 |
| PMC7769799 | Pierre K et al. | Gout in Pregnancy: A Rare Phenomenon. | Cureus | 2020 | CC-BY-3.0 |
| PMC7772176 | Adeyemi OA and Flaherty JP | Emphysematous Cystitis. | Cureus | 2020 | CC-BY-3.0 |
| PMC7774174 | Dorji P et al. | Bilateral retinal detachment in Goldenhar syndrome. | Indian journal of ophthalmology | 2020 | CC-BY-NC-SA-4.0 |
| PMC7774191 | Behera G et al. | Burkholderia cenocepacia keratitis. | Indian journal of ophthalmology | 2020 | CC-BY-NC-SA-4.0 |
| PMC7802700 | Dahl EH et al. | COVID-19 myocarditis and postinfection Bell's palsy. | BMJ case reports | 2021 | CC-BY-NC-4.0 |
| PMC7811805 | Sheth R and Malik D | Bilateral Hydronephrosis From Retroperitoneal Fibrosis. | Cureus | 2020 | CC-BY-3.0 |
| PMC7817230 | Smith AE et al. | Diagnosis of Neonatal Herpes Simplex Infection from the Placenta. | Case reports in pediatrics | 2020 | CC-BY-4.0 |
| PMC7837600 | Misseldine A et al. | Repair of a Giant Inguinal Hernia. | Cureus | 2020 | CC-BY-3.0 |
| PMC7841720 | Ghosh R et al. | Mixed Upper and Lower Motor Neuron Damage in Japanese Encephalitis Virus Infection. | Case reports in neurology | 2020 | CC-BY-NC-4.0 |
| PMC7879288 | Abaza A et al. | Posterior Uveal Effusion after Cataract Surgery. | Case reports in ophthalmology | 2021 | CC-BY-NC-4.0 |
| PMC7888687 | Kakurai M et al. | Starvation Ketoacidosis With Hypoglycemia in a Patient With Chronic Pancreatitis. | Cureus | 2021 | CC-BY-3.0 |
| PMC7899883 | Sugimoto K et al. | Metachronous primary cancer of the tongue and malignant lymphoma of the small intestine: A case report. | Medicine | 2021 | CC-BY-4.0 |
| PMC7903926 | Espiridion ED et al. | Illness Anxiety Disorder: A Case Report and Brief Review of the Literature. | Cureus | 2021 | CC-BY-3.0 |
| PMC7930898 | Eng-Frost J et al. | Managing asymptomatic severe rheumatic mitral stenosis in pregnancy: a case report. | European heart journal. Case reports | 2021 | CC-BY-NC-4.0 |
| PMC7931113 | Noh H et al. | Positional Nystagmus after Acute Vertiginous Attack in Meniere's Disease. | Audiology research | 2021 | CC-BY-4.0 |
| PMC7934248 | Pasricha TS and Kochar B | Vaping-associated esophagitis. | BMC gastroenterology | 2021 | CC-BY-4.0 |
| PMC7936015 | Rozis M et al. | Chronic Undiagnosed Brucellosis Presenting as Sciatica. | Cureus | 2021 | CC-BY-3.0 |
| PMC7943049 | Elagami MM et al. | An Unusual Presentation of Influenza-Induced Myositis. | Cureus | 2021 | CC-BY-3.0 |
| PMC7943265 | Kamali Aghdam M et al. | Croup Is One of the Clinical Manifestations of Novel Coronavirus in Children. | Case reports in pulmonology | 2021 | CC-BY-4.0 |
| PMC7945620 | Sharma R et al. | Hepatosplenic Bartonellosis in an Immunocompetent Teenager: An Atypical Presentation of Cat-Scratch Disease. | Cureus | 2021 | CC-BY-3.0 |
| PMC8016532 | Noordin NS et al. | Atypical Presentation of Cerebral Palsy and Seizures: A Case Report on Rasmussen's Encephalitis in an Adolescent. | Cureus | 2021 | CC-BY-3.0 |
| PMC8040613 | Chaudhry B et al. | Post COVID-19 MSSA pneumonia. | SAGE open medical case reports | 2021 | CC-BY-NC-4.0 |
| PMC8098779 | Brito Monteiro M et al. | Leptospirosis, a Re-emerging Threat. | Cureus | 2021 | CC-BY-3.0 |
| PMC8117258 | Ali A and Gupta PK | Change in Refractive Error Associated With the Use of Cannabidiol Oil. | Cureus | 2021 | CC-BY-3.0 |
| PMC8138243 | Rossetto JD et al. | Upper Eyelid Necrosis Secondary to Hordeolum: A Case Report. | Case reports in ophthalmology | 2021 | CC-BY-NC-4.0 |
| PMC8155794 | Shah MV et al. | Shigellosis Presenting as Meningism. | Cureus | 2021 | CC-BY-3.0 |
| PMC8167374 | Castle G and Heath G | Endogenous ocular nocardiosis. | GMS ophthalmology cases | 2021 | CC-BY-4.0 |
| PMC8177991 | Heydari AA et al. | Q Fever Endocarditis in Northeast Iran. | Case reports in infectious diseases | 2021 | CC-BY-4.0 |
| PMC8205596 | Padhi P and Topalovski M | Benign Metastasizing Leiomyoma of the Uterus with Pulmonary and Bone Metastases. | Case reports in obstetrics and gynecology | 2021 | CC-BY-4.0 |
| PMC8212923 | Simkhada N et al. | A Rare Case of Subacute Sclerosing Panencephalitis Presenting As Generalized Seizure. | Cureus | 2021 | CC-BY-3.0 |
| PMC8256546 | Romano S et al. | Infectious spondylodiscitis and kyphosis correction in an infant: a case report. | Italian journal of pediatrics | 2021 | CC-BY-4.0 |
| PMC8272419 | Min Z et al. | Ceftaroline-related acute eosinophilic pneumonia. | Lung India : official organ of Indian Chest Society | 2021 | CC-BY-NC-SA-4.0 |
| PMC8276433 | Lacasse M et al. | Erysipelas of the right arm due to Bordetella trematum: a case report. | Journal of medical case reports | 2021 | CC-BY-4.0 |
| PMC8278857 | Ndlovu M et al. | Disseminated nocardiosis in an immunocompetent patient. | African journal of thoracic and critical care medicine | 2019 | CC-BY-4.0 |
| PMC8283244 | Al Noumani J et al. | Brucellosis-Induced Hemophagocytic Lymphohistiocytosis. | Cureus | 2021 | CC-BY-3.0 |
| PMC8301726 | Heleno CT et al. | Fidaxomicin as a Salvage Therapy for Fulminant Clostridioides difficile Infection. | Cureus | 2021 | CC-BY-3.0 |
| PMC8313323 | Costa V et al. | An Interesting Case of Isolated False-Reactive Hepatitis B Surface Antigen. | Case reports in hepatology | 2021 | CC-BY-4.0 |
| PMC8346271 | Arhinful JS et al. | Caffeine-Induced Severe Erosive Esophagitis. | Cureus | 2021 | CC-BY-3.0 |
| PMC8383642 | Ramirez-Grueso R et al. | Intraparenchymal Meningioma. | Journal of medical cases | 2021 | CC-BY-NC-4.0 |
| PMC8395265 | Pandey A et al. | Aseptic meningitis and hydrocephalus secondary to neurosarcoidosis. | BMJ case reports | 2021 | CC-BY-NC-4.0 |
| PMC8411470 | Ferreira PM et al. | Hansen's disease - a forgotten disease? | JRSM open | 2021 | CC-BY-NC-4.0 |
| PMC8418873 | Rana D and Momin ZC | Young Onset Polyarticular Tophaceous Gout: Rare and Aggressive. | Cureus | 2021 | CC-BY-3.0 |
| PMC8460928 | Faruq RN et al. | Early-Onset Vascular Dementia in a 43-Year-Old Man with Accelerated Atherosclerotic Disease, Elevated Lipoprotein (a), and a Missense DNAJC5 Variant with Potential Association to Adult-Onset Ceroid Lipofuscinosis. | Case reports in neurology | 2021 | CC-BY-NC-4.0 |
| PMC8469538 | Becker P et al. | Treatment Modalities of Recurrent Oral Mucosal Melanoma In Situ. | Medicina (Kaunas, Lithuania) | 2021 | CC-BY-4.0 |
| PMC8473103 | Kamada M and Kenzaka T | A Case of Rubella Caused by Rubella Vaccination. | Vaccines | 2021 | CC-BY-4.0 |
| PMC8479388 | Sharifian R et al. | Pan-urethral stricture with epidermolysis bullosa (EB): A case report. | Urology case reports | 2021 | CC-BY-4.0 |
| PMC8480444 | Ali K et al. | Sodium-Glucose Co-transporter-2 Inhibitor-Induced Pruritus: Itching for Answers. | Cureus | 2021 | CC-BY-3.0 |
| PMC8483824 | Lee IH et al. | Systemic lupus erythematosus presenting as hyponatremia-associated rhabdomyolysis: A case report. | Medicine | 2021 | CC-BY-4.0 |
| PMC8489389 | Radwan A and Othman I | Hereditary hemochromatosis and JAK2-positive polycythemia vera. | Clinical case reports | 2021 | CC-BY-4.0 |
| PMC8493987 | Shariffudin NS et al. | A child with a rare presentation of ocular bartonellosis. | Taiwan journal of ophthalmology | 2021 | CC-BY-NC-SA-4.0 |
| PMC8494523 | Miriyala LKV and Avasthi D | Cutaneous Multiple Myeloma. | Cureus | 2021 | CC-BY-3.0 |
| PMC8505081 | Venugopalan Pathiyil D et al. | Severe Iron Deficiency Anemia Leading to Thrombocytosis With Arterial and Venous Thrombosis. | Cureus | 2021 | CC-BY-3.0 |
| PMC8511905 | Ferreira LCM et al. | Scarlet fever in an adult patient: A challenging diagnosis in an airway emergency. | SAGE open medical case reports | 2021 | CC-BY-NC-4.0 |
| PMC8515499 | Said M and Tirthani E | Gonococcal Infective Endocarditis Returns. | Cureus | 2021 | CC-BY-3.0 |
| PMC8521543 | Subadra K et al. | Oral Pemphigus Vulgaris. | Cureus | 2021 | CC-BY-3.0 |
| PMC8524677 | Anh Tuan T et al. | Cerebral spinal fluid positive pertussis encephalopathy in infants: Case reports. | SAGE open medical case reports | 2021 | CC-BY-NC-4.0 |
| PMC8537581 | Sjowall J et al. | Neoehrlichia mikurensis Causing Thrombosis and Relapsing Fever in a Lymphoma Patient Receiving Rituximab. | Microorganisms | 2021 | CC-BY-4.0 |
| PMC8543301 | Celik E and Gonen T | Cutaneous Anthrax on the Upper Eyelid. | Case reports in ophthalmology | 2021 | CC-BY-NC-4.0 |
| PMC8547376 | Stoyanov GS et al. | Cerebral Palsy, COVID-19, and Neurolipidosis in an 18-Year-Old Female. | Cureus | 2021 | CC-BY-3.0 |
| PMC8549391 | Halim I et al. | Melioidosis in Bihar, India: unearthing the first of many? | Access microbiology | 2021 | CC-BY-4.0 |
| PMC8564584 | Bagale G et al. | Recurrent Nephrolithiasis Due to Parathyroid Adenoma. | Cureus | 2021 | CC-BY-3.0 |
| PMC8570926 | Shahidatul-Adha M et al. | Pediatric Sinonasal Rhabdomyosarcoma Presented as Squint: A Case Report and Literature Review. | Cureus | 2021 | CC-BY-3.0 |
| PMC8573919 | Khatuni M et al. | Disseminated tuberculosis with myelofibrosis presentation: a case report. | Journal of medical case reports | 2021 | CC-BY-4.0 |
| PMC8578812 | Yehudina Y and Trypilka S | Lyme Borreliosis as a Trigger for Autoimmune Disease. | Cureus | 2021 | CC-BY-3.0 |
| PMC8579590 | Raghukumar S and Ravikumar CB | Bipolar herpes simplex infection in an human immunodeficiency virus-infected individual. | Indian journal of sexually transmitted diseases and AIDS | 2021 | CC-BY-NC-SA-4.0 |
| PMC8590521 | Carvalho JA et al. | Bone Marrow Granulomatosis in Acute Q Fever. | Cureus | 2021 | CC-BY-3.0 |
| PMC8592313 | Kandinata NN et al. | Stroke Secondary to Iron Deficiency Anemia: A Case Report. | Cureus | 2021 | CC-BY-3.0 |
| PMC8593111 | Zhang MW et al. | Case Report: Miles Surgery Ameliorates High Blood Pressure in a Rectal Carcinoma Patient With Essential Hypertension. | Frontiers in cardiovascular medicine | 2021 | CC-BY-4.0 |
| PMC8593532 | Rajabi MT et al. | Isolated Intraconal Meningioma. | Journal of ophthalmic & vision research | 2021 | CC-BY-4.0 |
| PMC8594106 | Kostoglou A et al. | Breast cancer-associated opsoclonus-myoclonus syndrome: a case report. | World journal of surgical oncology | 2021 | CC-BY-4.0 |
| PMC8597809 | Sopeyin A et al. | Ocular Neisseria gonorrhea in a patient on immune checkpoint inhibitors. | Oman journal of ophthalmology | 2021 | CC-BY-NC-SA-4.0 |
| PMC8608041 | Lencastre Monteiro R et al. | Q Fever: An Emerging Reality in Portugal. | Cureus | 2021 | CC-BY-3.0 |
| PMC8611547 | Shailaja B et al. | Induced delusional disorder: A case series. | Industrial psychiatry journal | 2021 | CC-BY-NC-SA-4.0 |
| PMC8646222 | Muhie OA et al. | Herpes Zoster Following Covaxin Receipt. | International medical case reports journal | 2021 | CC-BY-NC-3.0 |
| PMC8648486 | Ying NY et al. | Coronavirus Disease 2019 Presenting as Conjunctivitis. | Korean journal of family medicine | 2021 | CC-BY-NC-4.0 |
| PMC8702016 | Lin SH et al. | Choroidal metastasis with retinal detachment: A case report. | Medicine | 2021 | CC-BY-4.0 |
| PMC8707348 | Chantzaras AP et al. | Myocarditis in a Pediatric Patient with Campylobacter Enteritis: A Case Report and Literature Review. | Tropical medicine and infectious disease | 2021 | CC-BY-4.0 |
| PMC8712209 | Bogari AA et al. | Vibrio cholera Bacteremia Secondary to Ascending Cholangitis in a Patient Not on Chemotherapy or Immunosuppressants. | Cureus | 2021 | CC-BY-3.0 |
| PMC8712212 | Varkey T et al. | Schizoaffective Disorder and Concurrent Rhabdomyolysis. | Cureus | 2021 | CC-BY-3.0 |
| PMC8747992 | Kawaura R and Ohnishi M | Unilateral Isolated Hypoglossal Nerve Palsy Secondary to Tonsillitis. | Cureus | 2021 | CC-BY-3.0 |
| PMC8749146 | Gehrke F et al. | Dengue 2 serotype and yellow fever coinfection. | Access microbiology | 2021 | CC-BY-4.0 |
| PMC8758310 | Rowe MP and Balasanova AA | Occult Untreated Alcohol Use Disorder in a Patient with Recurrent Pituitary Macroadenoma. | Case reports in psychiatry | 2022 | CC-BY-4.0 |
| PMC8765093 | Menakuru SR et al. | Disseminated Intravascular Coagulation Due to Drinking Tonic Water. | Cureus | 2021 | CC-BY-3.0 |
| PMC8765565 | Alzanbagi A et al. | Infliximab-Associated Xanthogranulomatous Pyelonephritis: A Rare Complication. | Cureus | 2022 | CC-BY-3.0 |
| PMC8767221 | Mahajan PV et al. | Cell-based Therapy Approach for Drug-resistant Epilepsy. | Journal of epilepsy research | 2021 | CC-BY-NC-3.0 |
| PMC8802431 | Nakubulwa C et al. | Neonatal tetanus with good outcomes at a regional referral hospital in Eastern Uganda: a case report. | Journal of medical case reports | 2022 | CC-BY-4.0 |
| PMC8829671 | Abdolkarimi B et al. | Cutaneous diphtheria complicated oncologic reconstruction surgery in osteosarcoma. | Clinical case reports | 2022 | CC-BY-NC-4.0 |
| PMC8859512 | Kurihara M et al. | The challenge of differentiating tuberculous meningitis from bacterial meningitis. | Respirology case reports | 2022 | CC-BY-4.0 |
| PMC8864604 | Schiaffini R et al. | SARS-CoV-2 infection as possible downstream disease precipitator in autoantibody-positive insulin-dependent diabetes mellitus: a case report. | Italian journal of pediatrics | 2022 | CC-BY-4.0 |
| PMC8888020 | Maeda K et al. | A case of refractory urethritis with repeated doctor shopping. | IJU case reports | 2022 | CC-BY-4.0 |
| PMC8896932 | Suminaga Y et al. | Aplastic Anemia Treated with Eltrombopag during Pregnancy. | Case reports in obstetrics and gynecology | 2022 | CC-BY-4.0 |
| PMC8908693 | Jeon HJ et al. | Typhoid fever presenting with gastric ulcer bleeding. | BMC gastroenterology | 2022 | CC-BY-4.0 |
| PMC8942141 | Suarez J et al. | Impetigo Leishmaniasis Previously Diagnosed as Crusty Impetigo: A Case Study. | Cureus | 2022 | CC-BY-3.0 |
| PMC8947700 | Firpo S et al. | Human Rabies by Secondary Transmission in Argentina, 2021. | Diseases (Basel, Switzerland) | 2022 | CC-BY-4.0 |
| PMC8958119 | Buxton L and Hasan M | A Case of Chronic Aspiration Bronchiolitis. | Cureus | 2022 | CC-BY-3.0 |
| PMC8981806 | Castlemain BM and Castlemain BD | Case report: post-salmonellosis abscess positive for Salmonella Oranienburg. | BMC infectious diseases | 2022 | CC-BY-4.0 |
| PMC8983177 | Auriemma J | A "Boil" Being the Clue to Think beyond Typical Bacterial Pathogens in Community-Acquired Pneumonia. | Case reports in pediatrics | 2022 | CC-BY-4.0 |
| PMC8985341 | P K et al. | First glanders cases detected in Nepal underscore the need for surveillance and border controls. | BMC veterinary research | 2022 | CC-BY-4.0 |
| PMC9022314 | Jurgens L et al. | Retinal vascular occlusion in pregnancy: three case reports and a review of the literature. | Journal of medical case reports | 2022 | CC-BY-4.0 |
| PMC9083800 | Anbazhakan L et al. | Endobronchial lipoma. | Autopsy & case reports | 2022 | CC-BY-4.0 |
| PMC9106382 | Aylia FA et al. | Incisional Hernia Repair During Cesarean Section. | Cureus | 2022 | CC-BY-3.0 |
| PMC9106536 | Tellez-Garcia E et al. | Immunotherapy-Induced Eosinophilic Tracheitis. | Cureus | 2022 | CC-BY-3.0 |
| PMC9110233 | Hagimoto H et al. | Rapidly Progressive Bladder Cancer Diagnosed because of Spontaneous Bladder Rupture. | Case reports in urology | 2022 | CC-BY-4.0 |
| PMC9117821 | Sharma R et al. | Massive Lower Gastrointestinal Hemorrhage as a Complication of Severe Campylobacter Enteritis. | Cureus | 2022 | CC-BY-3.0 |
| PMC9183222 | Mendonca DDA et al. | Pulmonary atelectasis in a young dog with Cor pulmonale: clinical and radiographic follow-up. | Brazilian journal of veterinary medicine | 2022 | CC-BY-NC-4.0 |
| PMC9199561 | Arunpriyandan V et al. | Systemic Melioidosis Presenting as Septic Arthritis. | Cureus | 2022 | CC-BY-3.0 |
| PMC9262267 | Chu EC et al. | Chiropractic care of Parkinson's disease and deformity. | Journal of medicine and life | 2022 | CC-BY-3.0 |
| PMC9275530 | Sakhuja A et al. | Rare Angina: A Case Report of Ludwig's Angina. | Cureus | 2022 | CC-BY-3.0 |
| PMC9307397 | Bhaskar S and Abdul Rani MFB | MuSK-Myasthenia Gravis Unmasked by Hydroxychloroquine. | Case reports in medicine | 2022 | CC-BY-4.0 |
| PMC9319658 | Kang SY et al. | Darier Disease with Psoriasis. | Medicina (Kaunas, Lithuania) | 2022 | CC-BY-4.0 |
| PMC9375858 | Kwang Sheng N and Wan Hitam WH | Acute Blindness in the Elderly With Craniopharyngioma. | Cureus | 2022 | CC-BY-3.0 |
| PMC9399253 | Rabah H et al. | Gemella endocarditis. | IDCases | 2022 | CC-BY-4.0 |
| PMC9400676 | Ma JY and Liu JW | Disseminated Kaposi Sarcoma. | Clinical, cosmetic and investigational dermatology | 2022 | CC-BY-NC-3.0 |
| PMC9413868 | Mnejja M et al. | Actinomycosis of the middle turbinate. | Clinical case reports | 2022 | CC-BY-4.0 |
| PMC9428414 | Bijan S et al. | Bilateral Keratomalacia From Vitamin A Deficiency in Pancreatic Insufficiency. | Cureus | 2022 | CC-BY-3.0 |
| PMC9437661 | Odhar ZA et al. | A Case of Primary Endometriosis Associated With an Umbilical Hernia. | Cureus | 2022 | CC-BY-3.0 |
| PMC9464052 | Mathew D and Cucalon Calderon J | Mild-to-Moderate Croup Presentations in Patients With COVID-19 Infection. | Cureus | 2022 | CC-BY-3.0 |
| PMC9471204 | Dombret S et al. | Reactive arthritis after SARS-CoV-2 infection. | RMD open | 2022 | CC-BY-NC-4.0 |
| PMC9471502 | Upadhyaya A et al. | Scrub Typhus Meningoencephalitis: An Overlooked Entity. | Cureus | 2022 | CC-BY-3.0 |
| PMC9481196 | Dalal H et al. | A Primary Extracutaneous Presentation of Merkel Cell Carcinoma. | Cureus | 2022 | CC-BY-3.0 |
| PMC9498934 | Raja A et al. | Secondary Hypertension Due to Underlying Takayasu Arteritis. | Cureus | 2022 | CC-BY-3.0 |
| PMC9531704 | Shah D et al. | Bullous Pemphigoid Complicated by Sepsis. | Cureus | 2022 | CC-BY-3.0 |
| PMC9557164 | Shen Y et al. | Grisel's syndrome associated with mumps: A case report. | Frontiers in pediatrics | 2022 | CC-BY-4.0 |
| PMC9582131 | Zanotelli G et al. | Case Report: Para-infectious cranial nerve palsy after bacterial meningitis. | Frontiers in immunology | 2022 | CC-BY-4.0 |
| PMC9590627 | Calskan AM et al. | Delirium After Pregabalin Withdrawal. | Alpha psychiatry | 2021 | CC-BY-NC-4.0 |
| PMC9635406 | Kiani R et al. | Blurry Diagnosis of Ocular Syphilis. | Cureus | 2022 | CC-BY-3.0 |
| PMC9675100 | Vashakidze SA et al. | A case report of persistent drug-sensitive pulmonary tuberculosis after treatment completion. | BMC infectious diseases | 2022 | CC-BY-4.0 |
| PMC9695193 | Cardoso J et al. | Severe Leptospirosis: A Case Report. | Cureus | 2022 | CC-BY-3.0 |
| PMC9706792 | Gumruk Aslan S et al. | The unilateral hemispatial neglect phenomenon in right hemiplegia. | Turkish journal of physical medicine and rehabilitation | 2022 | CC-BY-NC-4.0 |
| PMC9715395 | Anthony S et al. | Post-COVID-19 Polymyositis: A Case Report. | Cureus | 2022 | CC-BY-3.0 |
| PMC9732912 | Lemus LF and Revelo E | Cervical Tuberculous Lymphadenitis. | Cureus | 2022 | CC-BY-3.0 |
| PMC9801585 | Serra G et al. | Congenital syphilis in a preterm newborn with gastrointestinal disorders and postnatal growth restriction. | Italian journal of pediatrics | 2022 | CC-BY-4.0 |
| PMC9807346 | Simonato FA et al. | A conservative treatment for eosinophilic cystitis. | IJU case reports | 2023 | CC-BY-4.0 |
| PMC9830648 | Osei N et al. | A Case of Non-cutaneous Kaposi Sarcoma. | Cureus | 2022 | CC-BY-3.0 |
| PMC9838678 | Arruda ACG et al. | Hypoparathyroidism and Fahr's syndrome: case series. | Jornal brasileiro de nefrologia | 2022 | CC-BY-4.0 |
| PMC9847327 | Owolabi M et al. | When Influenza, Bacterial Pneumonia, and COVID-19 Co-exist. | Cureus | 2022 | CC-BY-3.0 |
| PMC9853421 | Wolfe AG et al. | Case report: Cystic fibrosis with kwashiorkor: A rare presentation in the era of universal newborn screening. | Frontiers in pediatrics | 2022 | CC-BY-4.0 |
| PMC9864687 | Paz M et al. | Vaccine-Associated Rubella Caused by the RA 27/3 Strain. | Vaccines | 2022 | CC-BY-4.0 |
| PMC9874087 | Razali NA et al. | Case report: Bipolar disorder in 48,XXYY syndrome. | Frontiers in psychiatry | 2022 | CC-BY-4.0 |
| PMC9884498 | Alotaibi A et al. | Atypical Presentation of Scarlet Fever. | Cureus | 2022 | CC-BY-3.0 |
| PMC9946370 | Qasem A and Rabbani SA | Acute Kidney Injury Associated With Cholera. | Cureus | 2023 | CC-BY-3.0 |
| PMC9946759 | Bastos L et al. | Campylobacter fetus Cellulitis. | Cureus | 2023 | CC-BY-3.0 |
| PMC10024955 | Ferreira M et al. | Pulmonary Actinomycosis: A Diagnostic Challenge. | Cureus | 2023 | CC-BY-3.0 |
| PMC10042545 | Hinojosa OA and Ammari O | Herpes Simplex Virus-Associated Aplastic Anemia. | Cureus | 2023 | CC-BY-3.0 |
| PMC10108895 | Tun KM et al. | A Rare Case of Methotrexate-Induced Gastric Ulcer. | Cureus | 2023 | CC-BY-3.0 |
| PMC10117186 | Chaudhary A et al. | Retrobulbar Optic Neuritis Post Typhoid fever: Atypical Case Report. | Romanian journal of ophthalmology | 2023 | CC-BY-2.0 |
| PMC10141468 | Daramjav N et al. | Autoimmune Thyroiditis Shifting from Hashimoto's Thyroiditis to Graves' Disease. | Medicina (Kaunas, Lithuania) | 2023 | CC-BY-4.0 |
| PMC10150835 | Mohammad AW et al. | Checkpoint Inhibitor Colitis With Superimposed Clostridioides difficile Infection. | Cureus | 2023 | CC-BY-3.0 |
| PMC10151002 | Sejeeni NF et al. | A Case Report: Acute Rheumatic Fever or Something More? | Cureus | 2023 | CC-BY-3.0 |
| PMC10182765 | Solela G and Fedlu M | Rare Recurrence of Sydenham Chorea in an Adult: A Case Report. | International medical case reports journal | 2023 | CC-BY-NC-3.0 |
| PMC10220981 | Kosmidis CS et al. | Melanoma: BRAFi Rechallenge. | Medicina (Kaunas, Lithuania) | 2023 | CC-BY-4.0 |
| PMC10231546 | Bhattarai CD et al. | Dengue Fever in a Neonate: A Case Report. | JNMA; journal of the Nepal Medical Association | 2023 | CC-BY-4.0 |
| PMC10257861 | Kana T et al. | Sporadic Hemiplegic Migraine. | Cureus | 2023 | CC-BY-3.0 |
| PMC10276674 | Ravishankar R et al. | Dry eye in thalassemia. | Indian journal of ophthalmology | 2023 | CC-BY-NC-SA-4.0 |
| PMC10286678 | Thangatorai R | Pure Red Cell Aplasia Associated With Thymoma. | Cureus | 2023 | CC-BY-3.0 |
| PMC10309396 | Espiche C et al. | Invasive Meningococcal Disease and COVID-19 Co-Infection: A Case Report. | Cureus | 2023 | CC-BY-3.0 |
| PMC10331102 | Khan MAO et al. | Irritant contact dermatitis due to povidone-iodine following a surgical intervention: An unusual case report. | SAGE open medical case reports | 2023 | CC-BY-NC-4.0 |
| PMC10336269 | Garza-Morales R et al. | Primary Pancreatic Mature T-Cell Lymphoma as a Cause of Obstructive Jaundice: A Case Report and Review of the Literature. | Cureus | 2023 | CC-BY-3.0 |
| PMC10343134 | Sankaranantham M | Bilateral Tyson's abscess as a complication of acute gonorrhea. | Indian journal of sexually transmitted diseases and AIDS | 2023 | CC-BY-NC-SA-4.0 |
| PMC10359832 | Esposito M and Koroscil T | Remote Recurrent Primary Hyperparathyroidism in Auto-Transplanted Tissue. | Cureus | 2023 | CC-BY-3.0 |
| PMC10368958 | Deoghare S et al. | Recurrent Genital Herpes Triggering Ulcerative Pyoderma Gangrenosum. | Cureus | 2023 | CC-BY-3.0 |
| PMC10385709 | Khurana R et al. | Apert Syndrome - caveats of squint management. | Romanian journal of ophthalmology | 2023 | CC-BY-2.0 |
| PMC10418019 | Thakur M et al. | Refractive error changes and associated asthenopia observed after COVID-19 infection: Case reports from two continents. | Indian journal of ophthalmology | 2023 | CC-BY-NC-SA-4.0 |
| PMC10422905 | Kalara N and Manzano A | Mifepristone-Induced Hypothyroidism. | Journal of investigative medicine high impact case reports | 2023 | CC-BY-NC-4.0 |
| PMC10423017 | Rewis K et al. | A Rare Manifestation of Infectious Mononucleosis Tonsillitis. | Cureus | 2023 | CC-BY-3.0 |
| PMC10445045 | Vaghela N et al. | Acid Reflux: A Rare Adverse Effect of Duloxetine. | Cureus | 2023 | CC-BY-3.0 |
| PMC10475318 | Salih N et al. | A Case Report of Enteric Fever Caused by Consumption of Lettuce. | Cureus | 2023 | CC-BY-3.0 |
| PMC10495079 | Rios-Gomez M et al. | Polymyositis: A Case Report. | Cureus | 2023 | CC-BY-3.0 |
| PMC10499332 | Ayyar S et al. | Scedosporium Sinusitis: A Rare Opportunistic Infection. | Cureus | 2023 | CC-BY-3.0 |
| PMC10512765 | Poonuraparampil JA et al. | The Uneventful Use of Modern-Day Anesthetic Drugs in Post-polio Paralytic Patients: A Report of Three Cases. | Cureus | 2023 | CC-BY-3.0 |
| PMC10542600 | Khatri S et al. | Insights from neuroradiology in acute disseminated encephalomyelitis. | Radiology case reports | 2023 | CC-BY-4.0 |
| PMC10548267 | Xu W et al. | Case Report: Metagenomic next-generation sequencing applied in diagnosing psittacosis caused by Chlamydia psittaci infection. | Frontiers in cellular and infection microbiology | 2023 | CC-BY-4.0 |
| PMC10561902 | Castaneda K et al. | Generalized Tetanus in an Adult Patient. | Cureus | 2023 | CC-BY-3.0 |
| PMC10564263 | Ambrogetti R et al. | Pericarditis of Polyarteritis Nodosa. | Cureus | 2023 | CC-BY-3.0 |
| PMC10577803 | Lesjak V and Pirnat M | Diffuse Myocardial Calcifications Caused by Leptospirosis. | Cureus | 2023 | CC-BY-3.0 |
| PMC10601872 | Gigax MR et al. | First Reported Case of a Pyrophosphate Kidney Stone in a Human. | Case reports in nephrology and dialysis | 2023 | CC-BY-NC-4.0 |
| PMC10660153 | Nakamura T and Nishimura N | Pulmonary tuberculosis presenting with cluster sign and galaxy sign. | BMJ case reports | 2023 | CC-BY-NC-4.0 |
| PMC10661714 | Silva Mendes S et al. | Eosinophilic Gastroenteritis: Still a Diagnostic Challenge. | GE Portuguese journal of gastroenterology | 2023 | CC-BY-NC-4.0 |
| PMC10676268 | Correia de Sa A et al. | Listeriosis in Pregnancy: A Rare but High-Risk Infection. | Cureus | 2023 | CC-BY-3.0 |
| PMC10701349 | Ramdhani R et al. | 2,8-Dihydroxyadenine nephrolithiasis with chronic kidney disease in children: A case report and review of literature. | Urology case reports | 2023 | CC-BY-4.0 |
| PMC10710119 | Hussain A et al. | Unconventional Rocky Mountain Spotted Fever Presentation From Kentucky: A Compelling Case Report and Literature Review. | Cureus | 2023 | CC-BY-4.0 |
| PMC10724900 | Chahkandi M et al. | Cotyledonoid dissecting leiomyoma of the uterus: a case report and review of the literature. | Journal of medical case reports | 2023 | CC-BY-4.0 |
| PMC10742663 | Ciepucha HD et al. | Bacterial Pneumonia and Cryptogenic Pleuritis after Probable Monkeypox Virus Infection: A Case Report. | Infectious disease reports | 2023 | CC-BY-4.0 |
| PMC10750829 | Charfeddine A et al. | Rosai-Dorfman disease of the oral cavity. | Autopsy & case reports | 2023 | CC-BY-4.0 |
| PMC10785114 | Bindu RS et al. | A patient presenting with early syphilis and features of general paralysis of insane - An interesting case report in the 21st century! | Indian journal of sexually transmitted diseases and AIDS | 2023 | CC-BY-NC-SA-4.0 |
| PMC10836614 | Hower MR et al. | Perphenazine in Treatment-Resistant Schizophrenia. | Cureus | 2024 | CC-BY-4.0 |
| PMC10836936 | Moreau K et al. | High Risk of Acute Kidney Failure in Kidney Transplant Recipients Early after Bariatric Surgery. | Obesity facts | 2024 | CC-BY-NC-4.0 |
| PMC10867756 | Rajmohan S et al. | Immunoglobulin-G4 laryngitis with co-existing Peyronie's disease. | Brazilian journal of otorhinolaryngology | 2024 | CC-BY-4.0 |
| PMC10873515 | Miyauchi T et al. | Postmortem diagnosis of gestational psittacosis: A case report. | Acute medicine & surgery | 2024 | CC-BY-NC-4.0 |
| PMC10875532 | Klemm T et al. | Retreatment of symptomatic chronic bronchitis with bronchial rheoplasty. | BMJ case reports | 2024 | CC-BY-NC-4.0 |
| PMC10895553 | Bhargava A et al. | Toxic Megacolon: A Sequelae of Clostridioides difficile Infection in a Case of Necrotizing Fasciitis. | Cureus | 2024 | CC-BY-4.0 |
| PMC10921100 | Muco E et al. | Severe murine typhus complicated by multiple organ dysfunctions: A case report. | Caspian journal of internal medicine | 2024 | CC-BY-3.0 |
| PMC10924516 | Shrestha BB et al. | Incarcerated Littre's Umbilical Hernia: A Case Report. | JNMA; journal of the Nepal Medical Association | 2024 | CC-BY-4.0 |
| PMC11004720 | Ebihara M et al. | Laparoscopic Radical Total Gastrectomy and Pancreatosplenectomy for Synchronous Cancer of the Stomach and Pancreas. | Cureus | 2024 | CC-BY-4.0 |
| PMC11020662 | Guo X et al. | Unexplained recurrent high fever observed in a depressed adolescent. | BMC psychiatry | 2024 | CC-BY-4.0 |
| PMC11027768 | Bonanno J et al. | Perioperative Care of a Child With Hyperthyroidism. | Journal of medical cases | 2024 | CC-BY-NC-4.0 |
| PMC11060014 | Nelson JJ et al. | An Abnormal Presentation of Rocky Mountain Spotted Fever: A Case Report. | Cureus | 2024 | CC-BY-4.0 |
| PMC11060875 | Shahin L et al. | A Case of Ketorolac-Induced Aseptic Meningitis. | Cureus | 2024 | CC-BY-4.0 |
| PMC11087222 | Yildirim S et al. | Septic pulmonary embolism arising from a small temporal boil in a patient with diabetes mellitus type 2: A rare case report. | Clinical case reports | 2024 | CC-BY-4.0 |
| PMC11099301 | Sreiri N et al. | Chlamydia psittaci-related pleuro-myocarditis. | The Brazilian journal of infectious diseases : an official publication of the Brazilian Society of Infectious Diseases | 2024 | CC-BY-4.0 |
| PMC11123475 | Nallathambi N et al. | Carboplatin-Induced Hematuria With Obstructive Acute Kidney Injury. | Cureus | 2024 | CC-BY-4.0 |
| PMC11128668 | Li S et al. | Brief psychotic disorder related to areca nut use: a case report. | Frontiers in psychiatry | 2024 | CC-BY-4.0 |
| PMC11130563 | Sadik O et al. | Colchicine Therapy for Glenohumeral Osteoarthritis: A Case Report. | Cureus | 2024 | CC-BY-4.0 |
| PMC11134304 | Konagaya K et al. | Duodenal Ulcer Perforation Causing Acute Cholecystitis. | Cureus | 2024 | CC-BY-4.0 |
| PMC11137628 | Sener YZ et al. | A Challenging Case of Viral Pneumonia in the COVID-19 Pandemic Era. | Cureus | 2024 | CC-BY-4.0 |
| PMC11137641 | Siwicki RL et al. | Vitiligo and Prostate Cancer Correlation. | Cureus | 2024 | CC-BY-4.0 |
| PMC11139006 | Kariyawasam V and Shah K | Myocarditis Secondary to Human Monocytotrophic Ehrlichiosis. | Cureus | 2024 | CC-BY-4.0 |
| PMC11157463 | Itaya T et al. | Rocuronium Can Trigger a Hypertensive Crisis in a Patient With Paraganglioma: A Case Report. | Cureus | 2024 | CC-BY-4.0 |
| PMC11282383 | Shaligram R et al. | A Rare Case of Subacute Sclerosing Panencephalitis in an Immunized Patient. | Cureus | 2024 | CC-BY-4.0 |
| PMC11282747 | Bhatta OP et al. | Scrub typhus with hemorrhagic stroke: a case report. | Journal of medical case reports | 2024 | CC-BY-4.0 |
| PMC11298455 | Yang QF and Shu CM | Severe community-acquired pneumonia caused by Chlamydia abortus in China: a case report. | Frontiers in medicine | 2024 | CC-BY-4.0 |
| PMC11331673 | Saini V et al. | Various Presentations of Scrub Typhus: A Case Series. | Cureus | 2024 | CC-BY-4.0 |
| PMC11338173 | Ismail FA et al. | Congenital Rubella Syndrome: A Case Report from Somalia. | International medical case reports journal | 2024 | CC-BY-NC-3.0 |
| PMC11401603 | Berghi O et al. | Allergic Contact Dermatitis to Acrylates: A Case Report. | Cureus | 2024 | CC-BY-4.0 |
| PMC11411486 | Dube A et al. | A Challenging Case of Idiopathic Hypereosinophilic Syndrome: An Itching in the Brain. | Cureus | 2024 | CC-BY-4.0 |
| PMC11415568 | Lee D et al. | Severe measles with pneumonitis in an immunocompetent adult. | Clinical medicine (London, England) | 2024 | CC-BY-4.0 |
| PMC11439514 | Pak Y and Shin S | Seborrheic Dermatitis Treatment Using a Standardized Medical Insurance-Approved Korean Medicine: a case report. | Journal of pharmacopuncture | 2024 | CC-BY-NC-4.0 |
| PMC11451081 | Moussaoui J et al. | Olanzapine-Induced Acute Pulmonary Embolism. | Cureus | 2024 | CC-BY-4.0 |
| PMC11451095 | Bokhari SA et al. | Manic Episode Following Dengue Fever: A Case Report. | Cureus | 2024 | CC-BY-4.0 |
| PMC11457802 | Jamil H et al. | Isolated Trigeminal Mononeuropathy: A Possible COVID-19 Sequelae. | Cureus | 2024 | CC-BY-4.0 |
| PMC11466333 | Xie M et al. | Acute Renal Failure Secondary to Vibrio cholera Gastroenteritis in a United States Citizen, Corrected With Renal Replacement Therapy. | Journal of community hospital internal medicine perspectives | 2024 | CC-BY-NC-4.0 |
| PMC11470757 | Bartilotti Matos F et al. | Streptococcus pyogenes: An Unusual Cause of Urethritis. | Cureus | 2024 | CC-BY-4.0 |
| PMC11470969 | Brahmbhatt NK et al. | Acute Hemophagocytic Lymphohistiocytosis Due to Tularemia. | Cureus | 2024 | CC-BY-4.0 |
| PMC11524435 | Sodoma AM et al. | Pancreatic Tail Cyst Causing Hydronephrosis. | Cureus | 2024 | CC-BY-4.0 |
| PMC11558284 | Ogawa T et al. | Radiolunate Fusion After Pyogenic Arthritis Caused by Pinning for Scapholunate Dissociation. | Cureus | 2024 | CC-BY-4.0 |
| PMC11571608 | Palit P et al. | Bilateral Bell's Palsy With Herpes Zoster Virus. | Cureus | 2024 | CC-BY-4.0 |
| PMC11585395 | Kalantzi S et al. | Genital Herpes Zoster: A Report of a Rare Case. | Cureus | 2024 | CC-BY-4.0 |
| PMC11588351 | Kim SE et al. | Primary pulmonary follicular lymphoma. | Journal of surgical case reports | 2024 | CC-BY-4.0 |
| PMC11617506 | Guillot FH and Carey AR | Case report: HLA-B35-associated optic neuritis. | Frontiers in ophthalmology | 2024 | CC-BY-4.0 |
| PMC11661010 | Ledoux MS | ATP1A3-Associated Paroxysmal Dystonia. | Tremor and other hyperkinetic movements (New York, N.Y.) | 2024 | CC-BY-4.0 |
| PMC11662311 | Robayo-Amortegui H et al. | Endocarditis and ascending aortic aneurysm with aortic valve insufficiency secondary to late syphilis: Case report. | Science progress | 2024 | CC-BY-NC-4.0 |
| PMC11706303 | Baptista L et al. | An Unexpected Case of Generalized Tetanus. | Cureus | 2024 | CC-BY-4.0 |
| PMC11738103 | Aleksiev T et al. | Radiation-Associated Herpes Zoster: A Clinical Case. | Cureus | 2024 | CC-BY-4.0 |
| PMC11740158 | Ali U et al. | Apalutamide: A Cause of Neutropenic Sepsis. | Cureus | 2024 | CC-BY-4.0 |
| PMC11745189 | Ojaimi N et al. | Neuropsychiatric Manifestations of Syphilis. | Journal of community hospital internal medicine perspectives | 2024 | CC-BY-NC-4.0 |
| PMC11776913 | Sriram CK and Krishnaram AS | Donovanosis: Case series of a rare entity in the background of declining incidence worldwide. | Indian journal of sexually transmitted diseases and AIDS | 2024 | CC-BY-NC-SA-4.0 |
| PMC11787569 | Baptista C et al. | Triple M Overlap Syndrome: Myocarditis, Myositis and Myasthenia Gravis After a Single Administration of Pembrolizumab. | Cureus | 2025 | CC-BY-4.0 |
| PMC11924390 | Khallouki M et al. | Erysipeloid cutaneous Leishmaniasis treated with the combination of metronidazole and clarithromycin. | Oxford medical case reports | 2025 | CC-BY-4.0 |
| PMC11937884 | Banner J et al. | Recurrent amoxicillin-induced aseptic meningitis. | BMJ case reports | 2025 | CC-BY-NC-4.0 |
| PMC11964575 | Ito Y | Localized Leg Erythema as the Primary Symptom of Scarlet Fever: An Atypical Presentation. | Cureus | 2025 | CC-BY-4.0 |
| PMC11972556 | Moriarty SE et al. | Antipsychotic Polypharmacy for Treatment Resistant Schizoaffective Disorder: A Case Report. | Cureus | 2025 | CC-BY-4.0 |
| PMC12001296 | Sabet DT et al. | Persistent Trichomoniasis in Pregnancy: A Case Report Calling for Further Research to Alternative Antibiotic Treatment. | Cureus | 2025 | CC-BY-4.0 |
| PMC12143893 | Albear S et al. | Povidone-Iodine as an Adjuvant Therapy for Refractory Gonorrhea Keratoconjunctivitis: A Case Report. | Cureus | 2025 | CC-BY-4.0 |
| PMC12163087 | Lugo Rincon-Gallardo FJ et al. | Scrofuloderma and Miliary Tuberculosis in a 27-Year-Old Nurse. | Cureus | 2025 | CC-BY-4.0 |
| PMC12176368 | Aljawi A et al. | Monkeypox-Related Keratitis: Case Series. | Case reports in ophthalmology | 2025 | CC-BY-NC-4.0 |
| PMC12178950 | Allison J et al. | Tularemia: A Unique Presentation for a Rare Disease. | Cureus | 2025 | CC-BY-4.0 |
| PMC12282539 | Kramarov S et al. | Acute Transverse Myelitis in a Child Following Oral Live Polio Vaccine Administration. | International medical case reports journal | 2025 | CC-BY-NC-4.0 |
| PMC12285773 | Hong SE et al. | A Case of Graves' Disease Accompanied with Acute Hepatitis A Virus Infection. | The Korean journal of gastroenterology = Taehan Sohwagi Hakhoe chi | 2018 | CC-BY-NC-4.0 |
| PMC12307254 | Ito H et al. | Severe influenza A viral pneumonia in a hemodialysis patient: successful treatment with steroid pulse therapy. | CEN case reports | 2025 | CC-BY-4.0 |
| PMC12310724 | Yuan M and Xu R | Reduced nicotine dependence following traumatic brain injury in an elderly patient: a case report and literature review. | Frontiers in human neuroscience | 2025 | CC-BY-4.0 |
| PMC12320014 | Son MY et al. | Eosinophilic Esophagitis with Angina Pectoris. | The Korean journal of gastroenterology = Taehan Sohwagi Hakhoe chi | 2020 | CC-BY-NC-4.0 |
| PMC12325213 | Ji P et al. | Case Report: Tislelizumab-induced insulin-dependent diabetes mellitus: a case report and literature review. | Frontiers in pharmacology | 2025 | CC-BY-4.0 |
| PMC12332439 | Chan C et al. | Durvalumab-Induced Hypoparathyroidism. | AACE endocrinology and diabetes | 2025 | CC-BY-4.0 |
| PMC12479385 | Mima Y et al. | Long-Lasting Seborrheic Dermatitis Associated With Human Immunodeficiency Virus. | Cureus | 2025 | CC-BY-4.0 |
| PMC12488269 | Tueros B et al. | Atypical Erysipelas With Serohematic Bullae and Necrosis: A Delayed Diagnostic and Therapeutic Challenge. | Cureus | 2025 | CC-BY-4.0 |
| PMC12498551 | Cai ZZ et al. | Rotavirus gastroenteritis complicating meningitis caused by Bacteroides uniformis detected using mNGS: a case report and literature review. | Frontiers in medicine | 2025 | CC-BY-4.0 |
| PMC12513743 | Rodrigues Amaral M et al. | Severe Early-Onset Neonatal Listeriosis: An Unusual Diagnosis. | Cureus | 2025 | CC-BY-4.0 |
| PMC12523799 | Grace N et al. | Pathological investigation and microbiological confirmation of Bartonella quintana endocarditis: A case of trench fever without the trench or fever. | IDCases | 2025 | CC-BY-NC-4.0 |
| PMC12533549 | Khatal SJ et al. | The Many Faces of Enteric Fever: A Case Report on Septic Shock With Tachyarrhythmias, Icterus With Isolated Thrombocytopenia, and Enterocolitis With Leukopenia. | Cureus | 2025 | CC-BY-4.0 |
| PMC12539330 | Chandra E et al. | Amebiasis of the Gallbladder: A Rare Presentation. | Cureus | 2025 | CC-BY-4.0 |
| PMC12565060 | Cosic V et al. | Chlamydia Pneumoniae Pericarditis Complicated with Guillain-Barre Syndrome. | Life (Basel, Switzerland) | 2025 | CC-BY-4.0 |
| PMC12580614 | Hamed M and Karuppaswamy V | Hemopericardium Following Norovirus Gastroenteritis in a Child: An Uncommon Presentation. | Cureus | 2025 | CC-BY-4.0 |
| PMC12596223 | Yera HO et al. | Mitral Valve-in-Ring Approach for High-Risk Pannus-Related Mitral Stenosis. | Cureus | 2025 | CC-BY-4.0 |
| PMC12605314 | Bhattacharya S et al. | Dual Challenge: Managing Complicated Diphtheria in a Child With Acute Myeloid Leukemia. | Cureus | 2025 | CC-BY-4.0 |
| PMC12611043 | Boneva-Marutsova B et al. | Salmonellosis Outbreak in a Rottweiler Kennel Associated with Raw Meat-Based Diets. | Animals : an open access journal from MDPI | 2025 | CC-BY-4.0 |
| PMC12638169 | Yokoyama R et al. | Multiple Pyogenic Arthritis Caused by Edwardsiella tarda Bacteremia: A Case Report and Literature Review. | Case reports in infectious diseases | 2025 | CC-BY-4.0 |
| PMC12664774 | Tatsuki S et al. | A Case of Infectious Mononucleosis With Peritonsillar Abscess in a Middle-Aged Patient. | Cureus | 2025 | CC-BY-4.0 |
| PMC12701741 | Sabsabee M et al. | Dupilumab-Induced Myalgia and Enthesitis in a Pediatric Patient Treated for Severe Atopic Dermatitis. | Cureus | 2025 | CC-BY-4.0 |
| PMC12712784 | Raman R et al. | NXP-2-positive polymyositis associated with scrub typhus. | BMJ case reports | 2025 | CC-BY-NC-4.0 |
| PMC12716660 | Mendiratta V et al. | Ulcero-granulomatous donovanosis in a HIV positive male. | Indian journal of sexually transmitted diseases and AIDS | 2025 | CC-BY-NC-SA-4.0 |
| PMC12736639 | Fanourgiakis I et al. | A Rare Case of Adult Acquired Flatfoot Deformity (AAFD) With Chronic Atraumatic Subtalar Dislocation: Successful Reduction and Fusion of the Talonavicular and Talocalcaneal Joints. | Cureus | 2025 | CC-BY-4.0 |
| PMC12783932 | Al-Anbagi U et al. | Erythema Nodosum Leprosum Triggered by Herpes Simplex Infection: A Case Report. | Cureus | 2025 | CC-BY-4.0 |
| PMC12810074 | Altaho N and AlQusaimi R | Pediatric Bullous Impetigo: A Case Report and Literature Review. | Cureus | 2025 | CC-BY-4.0 |
| PMC12853780 | Wang F et al. | Treatment of alcohol use disorder via magnetic resonance-guided focused ultrasound ablation surgery. | Addiction science & clinical practice | 2026 | CC-BY-4.0 |
| PMC12935734 | Sakthivel S et al. | Zoledronic acid for chronic kidney disease-associated osteoporosis. | Archives of osteoporosis | 2026 | CC-BY-4.0 |
| PMC12936750 | Le Feur L et al. | Subacute sclerosing panencephalitis in a child six years after measles infection. | IDCases | 2026 | CC-BY-4.0 |
| PMC13182670 | Varghese AS et al. | Beyond Painful Bones and Renal Stones: Acute Crystal Arthropathy of Dual Aetiology May Be an Unforeseen Complication Following Parathyroid Surgery. | Cureus | 2026 | CC-BY-4.0 |
| PMC13281855 | Odiit A et al. | Rare Survival of a 9-Year-Old Boy Managed for Post-Neonatal Tetanus Without Intensive Care at Soroti Regional Referral Hospital, Uganda: A Case Report. | International medical case reports journal | 2026 | CC-BY-NC-4.0 |
| PMC13552307 | Guo X et al. | Delayed diagnosis and genetic testing in spinal muscular atrophy: a case series. | Annals of medicine | 2026 | CC-BY-4.0 |
