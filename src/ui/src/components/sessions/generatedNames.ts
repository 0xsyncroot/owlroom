// Folders are named "<adjective>-<plant>" when nobody names them
// (`src/names`). Such a name says nothing about the work in them. The test
// next to this file holds the list against the one in Rust.

export const PLANTS: readonly string[] = `
  aster azalea begonia bluebell camellia carnation chrysanthemum clover columbine
  cornflower cosmos crocus daffodil dahlia daisy dandelion delphinium foxglove freesia
  gardenia geranium gladiolus hawthorn heather hibiscus hollyhock honeysuckle hyacinth
  hydrangea iris jasmine jonquil larkspur lavender lilac lily lotus lupin magnolia marigold
  morning-glory myrtle narcissus orchid pansy peony periwinkle petunia poppy primrose
  protea ranunculus rhododendron rose snapdragon sunflower sweetpea thistle tulip verbena
  violet wisteria zinnia basil chamomile cilantro dill fennel ginger lemongrass marjoram
  mint oregano parsley rosemary saffron sage tarragon thyme acacia birch cedar cypress
  elder elm hazel hemlock holly juniper maple oak olive pine rowan spruce willow yew bamboo
  bracken fern ivy lichen moss reed sorrel tansy woad
`
  .trim()
  .split(/\s+/);

const GENERATED = new RegExp(`^[a-z]+-(?:${PLANTS.join("|")})(?:-\\d+|-fork)*$`);

/** Whether the name was made up. A copy keeps the name of its source. */
export function isGeneratedName(name: string): boolean {
  return GENERATED.test(name);
}
