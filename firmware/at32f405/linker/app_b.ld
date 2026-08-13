ENTRY(Reset_Handler)
/* Word-aligned top of SRAM. Keep below NP_AT32_SRAM_END so images still pass
 * field units that validated reset SP with a strict less-than check. */
_estack = 0x200197FC;
_Min_Heap_Size = 0x100;
_Min_Stack_Size = 0x1000;
MEMORY { FLASH (rx) : ORIGIN = 0x08022000, LENGTH = 116K RAM (xrw) : ORIGIN = 0x20000000, LENGTH = 102K }
INCLUDE common.ld
