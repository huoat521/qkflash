                AREA    FACTORY_IMAGE, DATA, READONLY, ALIGN=2
                EXPORT  __factory_image_start
                EXPORT  __factory_image_end

__factory_image_start
                INCBIN  Objects\Factory\qkflash_at32_factory.bin
__factory_image_end

                END
